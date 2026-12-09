use crate::animation::JointWeightsTable;
use critical_point_macros::{csharp_enum, csharp_out};
use glam::Vec3Swizzles;
use glam_ext::Vec2xz;
use libm;
use std::f32::consts::PI;
use std::fmt::Debug;
use std::rc::Rc;
use std::u16;

use crate::consts::{CFG_SPF, EMPTY_JOINT_WEIGHT_INDEX, MAX_ACTION_ANIMATIONS};
use crate::input::{RefInputEventQueue, WorldMoveState};
use crate::instance::{InstActionMoveFree, InstActionMoveFreeStop};
use crate::logic::action::base::{
    ActionStartArgs, ActionStartReturn, ActionUpdateReturn, ContextAction, LogicActionAny, LogicActionBase,
    LogicActionStatus, StateActionAnimation, StateActionAny, StateActionBase, impl_state_action,
};
use crate::logic::action::root_motion::{LogicMultiRootMotion, StateMultiRootMotion};
use crate::logic::game::ContextUpdateEx;
use crate::utils::{
    ActionType, ArrayVec, Castable, XResult, calc_fade_in, calc_fade_inout, calc_fade_out, extend, lerp, loose_ge,
    loose_le, s2ff_round, strict_gt, update_fade_in, xres, xresf,
};

#[csharp_enum]
#[repr(u8)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    serde::Serialize,
    serde::Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[rkyv(derive(Debug))]
pub enum ActionMoveFreeMode {
    Start,
    Move,
    Turn,
    Stop1,
    Stop2,
}

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, rkyv::Archive, serde::Serialize, serde::Deserialize, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateActionMoveFree {
    pub _base: StateActionBase,

    pub mode: ActionMoveFreeMode,
    pub smooth_move_switch: bool,
    pub start_anim_idx: u16,
    pub turn_anim_idx: u16,
    pub stop_anim_idx: u16,

    pub anim_time: f32,
    pub start_turn_angle_step: Vec2xz,
    pub smooth_move_start_speed: f32,
    pub stop_prev_mode: ActionMoveFreeMode,
    pub stop_prev_anim_time: f32,
    pub root_motion: StateMultiRootMotion,
}

extend!(StateActionMoveFree, StateActionBase);
impl_state_action!(StateActionMoveFree, MoveFree, "MoveFree");

///
/// Move action designs specifically for player-controlled characters.
///
/// In order to respond to player input more quickly, the start, loop, turn, and stop phases of
/// this action all need to consider rapid stopping and switching.
///
#[repr(C)]
#[derive(Debug)]
pub(crate) struct LogicActionMoveFree {
    _base: LogicActionBase,
    inst: Rc<InstActionMoveFree>,
    player_inputs: Option<RefInputEventQueue>,
    turn_angle_step: Vec2xz,
    turn_cos_step: f32,
    joint_weight_no_arm: u8,
    joint_weight_arm: u8,

    mode: ActionMoveFreeMode,
    smooth_move_switch: bool,
    start_anim_idx: u16,
    turn_anim_idx: u16,
    stop_anim_idx: u16,

    anim_time: f32,
    start_turn_angle_step: Vec2xz,
    smooth_move_start_speed: f32,
    stop_prev_mode: ActionMoveFreeMode,
    stop_prev_anim_time: f32,
    root_motion: LogicMultiRootMotion,
}

extend!(LogicActionMoveFree, LogicActionBase);

impl LogicActionMoveFree {
    pub fn new(
        ctx: &mut ContextUpdateEx,
        inst_act: Rc<InstActionMoveFree>,
        jwt: Option<Rc<JointWeightsTable>>,
    ) -> XResult<LogicActionMoveFree> {
        let root_motion =
            LogicMultiRootMotion::new_with_capacity(ctx, inst_act.animations(), inst_act.animations_count())?;

        let turn_angle_step = Vec2xz::from_angle(PI / s2ff_round(inst_act.turn_time).max(1.0));
        let turn_cos_step = libm::cosf(PI / s2ff_round(inst_act.turn_time).max(1.0));

        Ok(LogicActionMoveFree {
            _base: LogicActionBase {
                keep_level: inst_act.keep_level,
                poise_level: inst_act.poise_level,
                ..LogicActionBase::new(ctx.identity.gen_action_id(), inst_act.clone())
            },
            inst: inst_act.clone(),
            player_inputs: None,
            turn_angle_step,
            turn_cos_step,

            joint_weight_no_arm: match jwt.as_ref() {
                Some(jwt) => jwt.get_index("NoArm"),
                None => EMPTY_JOINT_WEIGHT_INDEX,
            },
            joint_weight_arm: match jwt.as_ref() {
                Some(jwt) => jwt.get_index("Arm"),
                None => EMPTY_JOINT_WEIGHT_INDEX,
            },

            mode: ActionMoveFreeMode::Move,
            smooth_move_switch: false,
            start_anim_idx: u16::MAX,
            turn_anim_idx: u16::MAX,
            stop_anim_idx: u16::MAX,

            anim_time: 0.0,
            start_turn_angle_step: Vec2xz::ZERO,
            smooth_move_start_speed: 0.0,
            stop_prev_mode: ActionMoveFreeMode::Move,
            stop_prev_anim_time: 0.0,
            root_motion,
        })
    }
}

unsafe impl LogicActionAny for LogicActionMoveFree {
    #[inline]
    fn typ(&self) -> ActionType {
        ActionType::MoveFree
    }

    fn restore(&mut self, state: &(dyn StateActionAny + 'static)) -> XResult<()> {
        if state.id != self._base.id {
            return xresf!(LogicIDMismatch; "state.id={}, self.id={}", state.id, self._base.id);
        }
        let state = state.cast::<StateActionMoveFree>()?;

        self._base.restore(&state._base);
        self.mode = state.mode;
        self.smooth_move_switch = state.smooth_move_switch;
        self.start_anim_idx = state.start_anim_idx;
        self.turn_anim_idx = state.turn_anim_idx;
        self.stop_anim_idx = state.stop_anim_idx;

        self.anim_time = state.anim_time;
        self.start_turn_angle_step = state.start_turn_angle_step;
        self.smooth_move_start_speed = state.smooth_move_start_speed;
        self.stop_prev_mode = state.stop_prev_mode;
        self.stop_prev_anim_time = state.stop_prev_anim_time;
        self.root_motion.restore(&state.root_motion);
        Ok(())
    }

    fn save(&self) -> Box<dyn StateActionAny> {
        let mut state = StateActionMoveFree {
            _base: self._base.save(self.typ()),
            mode: self.mode,
            smooth_move_switch: self.smooth_move_switch,
            start_anim_idx: self.start_anim_idx,
            turn_anim_idx: self.turn_anim_idx,
            stop_anim_idx: self.stop_anim_idx,

            anim_time: self.anim_time,
            start_turn_angle_step: self.start_turn_angle_step,
            smooth_move_start_speed: self.smooth_move_start_speed,
            stop_prev_mode: self.stop_prev_mode,
            stop_prev_anim_time: self.stop_prev_anim_time,
            root_motion: self.root_motion.save(),
        };
        self.collect_animation(&mut state.animations);
        Box::new(state)
    }

    fn start(
        &mut self,
        ctx: &mut ContextUpdateEx,
        ctxa: &mut ContextAction,
        args: &ActionStartArgs,
    ) -> XResult<ActionStartReturn> {
        self._base.start(ctx, ctxa, args)?;

        if ctxa.inst_chara.is_player {
            self.player_inputs = Some(ctx.input.player_inputs(ctxa.chara_id)?);
        }
        else {
            log::warn!(
                "LogicActionMoveFree::start: non-player character, action_id={}, tmpl_action={}, chara_id={}, tmpl_character={}",
                self.id,
                self.inst.tmpl_id,
                ctxa.chara_id,
                ctxa.inst_chara.tmpl_character,
            );
        }

        let mut ret = ActionStartReturn::new();
        if self.try_enter_smooth(ctxa, args)? {
            ret.prev_fade_update = true;
        }
        else {
            let world_move = match &self.player_inputs {
                Some(player_inputs) => player_inputs.borrow().last_variables()?.world_move(),
                None => WorldMoveState::default(),
            };
            self.prepare_start(ctxa, world_move)?;
        }
        Ok(ret)
    }

    fn update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<ActionUpdateReturn> {
        self._base.update(ctx, ctxa)?;

        let world_move = match &self.player_inputs {
            Some(player_inputs) => player_inputs.borrow().last_variables()?.world_move(),
            None => WorldMoveState::default(),
        };

        let res = match self.mode {
            ActionMoveFreeMode::Start => self.update_start(ctxa, world_move)?,
            ActionMoveFreeMode::Move => self.update_move(ctxa, world_move)?,
            ActionMoveFreeMode::Turn => self.update_turn(ctxa)?,
            ActionMoveFreeMode::Stop1 => self.update_stop1(ctxa)?,
            ActionMoveFreeMode::Stop2 => self.update_stop2(ctxa)?,
        };

        if let Operation::Enter(enter) = res.operation {
            match enter.new_mode {
                ActionMoveFreeMode::Move => self.prepare_move(ctxa, &enter)?,
                ActionMoveFreeMode::Turn => self.prepare_turn(ctxa, &enter)?,
                ActionMoveFreeMode::Stop1 => self.prepare_stop1(ctxa, &enter)?,
                ActionMoveFreeMode::Stop2 => self.prepare_stop2(ctxa, &enter)?,
                ActionMoveFreeMode::Start => {
                    return xres!(Unexpected; "unreachable start")?;
                }
            }
        }
        else if matches!(res.operation, Operation::Exit) {
            self.stop(ctx, ctxa)?;
        }

        let mut ret = ActionUpdateReturn::new(res.new_direction);
        if self.smooth_move_switch && self.fade_in_weight < 1.0 {
            ret.set_velocity(
                res.new_direction.as_vec3a() * lerp(self.smooth_move_start_speed, res.new_speed, self.fade_in_weight),
            );
        }
        else {
            ret.set_velocity(res.new_direction.as_vec3a() * res.new_speed);
        }
        Ok(ret)
    }

    fn fade_start(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<bool> {
        self._base.fade_start(ctx, ctxa)?;
        Ok(self.mode == ActionMoveFreeMode::Move)
    }

    fn fade_update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<()> {
        self._base.fade_update(ctx, ctxa)?;
        self.fade_update_impl(ctxa)
    }
}

#[derive(Debug)]
struct UpdateRes {
    new_direction: Vec2xz,
    new_speed: f32,
    operation: Operation,
}

impl UpdateRes {
    #[inline]
    fn new(new_direction: Vec2xz) -> Self {
        Self {
            new_direction,
            new_speed: 0.0,
            operation: Operation::Keep,
        }
    }

    #[inline]
    fn is_keep(&self) -> bool {
        matches!(self.operation, Operation::Keep)
    }

    #[inline]
    fn set_dir_speed(&mut self, direction: Vec2xz, speed: f32) {
        self.new_direction = direction;
        self.new_speed = speed;
    }

    #[inline]
    fn enter(&mut self, new_mode: ActionMoveFreeMode, anim_idx: u16) {
        self.operation = Operation::Enter(OptEnter { new_mode, anim_idx });
    }

    #[inline]
    fn exit(&mut self) {
        self.operation = Operation::Exit;
    }
}

#[derive(Debug, Default)]
enum Operation {
    #[default]
    Keep,
    Enter(OptEnter),
    Exit,
}

#[derive(Debug)]
struct OptEnter {
    new_mode: ActionMoveFreeMode,
    anim_idx: u16,
}

impl LogicActionMoveFree {
    #[inline]
    fn init_anim(&mut self, mode: ActionMoveFreeMode, anim_idx: u16) {
        self.mode = mode;
        match mode {
            ActionMoveFreeMode::Start => self.start_anim_idx = anim_idx,
            ActionMoveFreeMode::Turn => self.turn_anim_idx = anim_idx,
            ActionMoveFreeMode::Stop1 => self.stop_anim_idx = anim_idx,
            ActionMoveFreeMode::Stop2 => self.stop_anim_idx = anim_idx,
            ActionMoveFreeMode::Move => {}
        }

        self.anim_time = 0.0;
        self.keep_level = self.inst.keep_level;
    }

    fn prepare_start(&mut self, ctxa: &mut ContextAction, world_move: WorldMoveState) -> XResult<ActionStartReturn> {
        let inst_act = self.inst.clone();
        let chara_dir = ctxa.chara_phy.direction_xz();
        let move_dir = world_move.move_dir().unwrap_or(chara_dir);
        let angle = chara_dir.angle_to(move_dir);

        if let Some((start_idx, start)) = inst_act.find_start_by_angle(angle) {
            self.init_anim(ActionMoveFreeMode::Start, start_idx as u16);
            self.keep_level = inst_act.keep_level_special;
            self.start_turn_angle_step = Vec2xz::from_angle(angle / s2ff_round(start.turn_in_place_end + CFG_SPF));
            self.root_motion.set_local_id(start.anim.local_id, 0.0)?;
        }
        else {
            self.init_anim(ActionMoveFreeMode::Move, 0);
            self.root_motion.set_local_id(inst_act.anim_move.local_id, 0.0)?;
        }
        Ok(ActionStartReturn::new())
    }

    fn update_start(&mut self, ctxa: &mut ContextAction, world_move: WorldMoveState) -> XResult<UpdateRes> {
        let inst_act = self.inst.clone();
        let chara_dir = ctxa.chara_phy.direction_xz();
        let start = &inst_act.starts[self.start_anim_idx as usize];
        let mut res = UpdateRes::new(chara_dir);

        self.anim_time += ctxa.time_step;

        if strict_gt!(self.anim_time, start.turn_in_place_end) {
            self.keep_level = inst_act.keep_level;
        }

        if self.fade_in_weight < 1.0 {
            if !self.smooth_move_switch {
                self.fade_in_weight = start.anim.fade_in_weight(self.fade_in_weight, ctxa.time_step);
            }
            else {
                self.fade_in_weight =
                    update_fade_in(self.fade_in_weight, ctxa.time_step, self.inst.smooth_move_duration);
                if self.fade_in_weight >= 1.0 {
                    self.smooth_move_switch = false;
                }
            }
        }

        self.root_motion.update(start.anim.ratio_saturating(self.anim_time))?;
        let speed = self.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step * self.inst.speed_ratio;
        res.set_dir_speed(chara_dir, speed); // Setup default values

        'X: {
            // Turn inplace
            if loose_le!(self.anim_time, start.turn_in_place_end + CFG_SPF) {
                let chara_dir = ctxa.chara_phy.direction_xz();
                let new_direction = self.start_turn_angle_step.rotate(chara_dir);
                res.set_dir_speed(new_direction, speed);
                // println!(
                //     "update_start(trun) => self.anim_time:{} chara_dir:{:?} new_direction:{:?}",
                //     self.anim_time, chara_dir, new_direction
                // );
            }
            else {
                // Move
                if let Some(move_dir) = world_move.move_dir() {
                    let diff_cos = chara_dir.dot(move_dir);
                    let diff_cross_sign = chara_dir.angle_to_sign(move_dir);

                    // Enter turn animation
                    if !inst_act.check_direct_turn_by_cos(diff_cos, diff_cross_sign) {
                        let angle = chara_dir.angle_to(move_dir);
                        if let Some((turn_idx, _)) = inst_act.find_turn_by_angle(angle) {
                            // TODO: ...
                            res.enter(ActionMoveFreeMode::Turn, turn_idx as u16);
                            break 'X;
                        }
                    }

                    // Direct turn
                    let new_direction = if diff_cos >= self.turn_cos_step {
                        move_dir
                    }
                    else {
                        let mut step_vec = self.turn_angle_step;
                        step_vec.z *= diff_cross_sign;
                        step_vec.rotate(chara_dir)
                    };
                    res.set_dir_speed(new_direction, speed);
                }
                // Stop
                else {
                    if loose_le!(self.anim_time, start.quick_stop_end) {
                        res.exit();
                    }
                    else {
                        let phase = inst_act
                            .anim_move
                            .ratio_saturating(inst_act.anim_move.duration - (start.anim.duration - self.anim_time));
                        match inst_act.find_stop_by_phase(phase) {
                            Some((stop_idx, InstActionMoveFreeStop::Stop1(_))) => {
                                res.enter(ActionMoveFreeMode::Stop1, stop_idx as u16);
                            }
                            Some((stop_idx, InstActionMoveFreeStop::Stop2(_))) => {
                                res.enter(ActionMoveFreeMode::Stop2, stop_idx as u16);
                            }
                            None => res.exit(),
                        };
                    }
                }
            }
        }

        if res.is_keep() && loose_ge!(self.anim_time, start.anim.duration) {
            res.enter(ActionMoveFreeMode::Move, u16::MAX);
        }
        return Ok(res);
    }

    fn prepare_move(&mut self, _ctxa: &mut ContextAction, _change: &OptEnter) -> XResult<()> {
        if self.mode != ActionMoveFreeMode::Move {
            self.init_anim(ActionMoveFreeMode::Move, 0);
            self.root_motion.set_local_id(self.inst.anim_move.local_id, 0.0)?;
        }
        Ok(())
    }

    fn update_move(&mut self, ctxa: &mut ContextAction, world_move: WorldMoveState) -> XResult<UpdateRes> {
        let inst_act = self.inst.clone();
        let chara_dir = ctxa.chara_phy.direction_xz();
        let mut res = UpdateRes::new(chara_dir);

        self.anim_time += ctxa.time_step;

        self.root_motion
            .update(self.inst.anim_move.ratio_unsafe(self.anim_time))?;
        let speed = self.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step * self.inst.speed_ratio;
        res.set_dir_speed(chara_dir, speed); // Setup default values

        'X: {
            // Move
            if let Some(move_dir) = world_move.move_dir() {
                let diff_cos = chara_dir.dot(move_dir);
                let diff_cross_sign = chara_dir.angle_to_sign(move_dir);

                // Enter turn animation
                if !inst_act.check_direct_turn_by_cos(diff_cos, diff_cross_sign) {
                    let angle = chara_dir.angle_to(move_dir);
                    if let Some((turn_idx, _)) = inst_act.find_turn_by_angle(angle) {
                        // TODO: ...
                        res.enter(ActionMoveFreeMode::Turn, turn_idx as u16);
                        break 'X;
                    }
                }

                // Direct turn
                let new_direction = if diff_cos >= self.turn_cos_step {
                    move_dir
                }
                else {
                    let mut step_vec = self.turn_angle_step;
                    step_vec.z *= diff_cross_sign;
                    step_vec.rotate(chara_dir)
                };
                res.set_dir_speed(new_direction, speed);
            }
            // Stop
            else {
                let phase = inst_act.anim_move.ratio_warpping(self.anim_time);
                match inst_act.find_stop_by_phase(phase) {
                    Some((stop_idx, InstActionMoveFreeStop::Stop1(_))) => {
                        res.enter(ActionMoveFreeMode::Stop1, stop_idx as u16);
                    }
                    Some((stop_idx, InstActionMoveFreeStop::Stop2(_))) => {
                        res.enter(ActionMoveFreeMode::Stop2, stop_idx as u16);
                    }
                    None => res.exit(),
                };
            }
        }

        return Ok(res);
    }

    fn prepare_turn(&mut self, _ctxa: &mut ContextAction, _goto: &OptEnter) -> XResult<()> {
        unimplemented!()
    }

    fn update_turn(&mut self, _ctxa: &mut ContextAction) -> XResult<UpdateRes> {
        unimplemented!()
    }

    fn prepare_stop1(&mut self, _ctxa: &mut ContextAction, enter: &OptEnter) -> XResult<()> {
        self.stop_prev_mode = self.mode;
        self.stop_prev_anim_time = self.anim_time;

        self.init_anim(ActionMoveFreeMode::Stop1, enter.anim_idx);

        let stop1 = self.inst.stops[enter.anim_idx as usize].unwrap_stop1();
        self.root_motion.set_local_id(stop1.anim.local_id, 0.0)?;

        self.set_derive_self(true);
        Ok(())
    }

    fn update_stop1(&mut self, ctxa: &mut ContextAction) -> XResult<UpdateRes> {
        let chara_dir = ctxa.chara_phy.direction_xz();
        let inst_act = self.inst.clone();
        let stop1 = inst_act.stops[self.stop_anim_idx as usize].unwrap_stop1();
        let mut res = UpdateRes::new(chara_dir);

        self.anim_time += ctxa.time_step;

        // self.keep_level = match loose_le!(adjusted_time, stop1.speed_down_end) {
        //     true => self.inst.keep_level_special,
        //     false => self.inst.keep_level,
        // };

        self.root_motion.update(stop1.anim.ratio_saturating(self.anim_time))?;
        let speed: f32 =
            self.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step * self.inst.speed_ratio;
        res.set_dir_speed(chara_dir, speed);

        if loose_ge!(self.anim_time, stop1.anim.duration) {
            res.exit();
        }
        return Ok(res);
    }

    fn prepare_stop2(&mut self, _ctxa: &mut ContextAction, enter: &OptEnter) -> XResult<()> {
        self.stop_prev_mode = self.mode;
        self.stop_prev_anim_time = self.anim_time;

        self.init_anim(ActionMoveFreeMode::Stop2, enter.anim_idx);

        let stop2 = self.inst.stops[enter.anim_idx as usize].unwrap_stop2();
        self.root_motion.set_local_id(stop2.anim_stop.local_id, 0.0)?;

        self.set_derive_self(true);
        Ok(())
    }

    fn update_stop2(&mut self, ctxa: &mut ContextAction) -> XResult<UpdateRes> {
        let chara_dir = ctxa.chara_phy.direction_xz();
        let inst_act = self.inst.clone();
        let stop2 = inst_act.stops[self.stop_anim_idx as usize].unwrap_stop2();
        let mut res = UpdateRes::new(chara_dir);

        self.anim_time += ctxa.time_step;

        // self.keep_level = match loose_le!(adjusted_time, stop2.speed_down_end) {
        //     true => self.inst.keep_level_special,
        //     false => self.inst.keep_level,
        // };

        self.root_motion
            .update(stop2.anim_stop.ratio_saturating(self.anim_time))?;
        let speed: f32 =
            self.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step * self.inst.speed_ratio;
        res.set_dir_speed(chara_dir, speed);

        if loose_ge!(self.anim_time, stop2.anim_stop.duration) {
            res.exit();
        }
        return Ok(res);
    }

    fn try_enter_smooth(&mut self, ctxa: &mut ContextAction, args: &ActionStartArgs) -> XResult<bool> {
        // fn init_smooth(
        //     zelf: &mut LogicActionMoveFree,
        //     prev_mov: &LogicActionMoveFree,
        //     mode: ActionMoveFreeMode,
        //     anim_idx: u16,
        // ) {
        //     zelf.init_anim(mode, anim_idx);
        //     zelf.smooth_move_switch = true;
        //     zelf.fade_in_weight = 0.0;
        //     zelf.keep_level = prev_mov.keep_level;
        // }

        // let prev_act = ok_or!(args.prev_action; return Ok(false));
        // let inst_act = self.inst.clone();

        // if !inst_act.smooth_move_froms.contains(&prev_act.tmpl_id()) {
        //     return Ok(false);
        // }

        // if let Ok(prev_mov) = prev_act.cast::<LogicActionMoveFree>() {
        //     if prev_mov.mode == ActionMoveFreeMode::Move {
        //         let prev_adjusted_time = prev_mov.anim_time + prev_mov.anim_offset_time;
        //         let prev_ratio = prev_mov.inst.anim_move.ratio_warpping(prev_adjusted_time);

        //         init_smooth(self, &prev_mov, ActionMoveFreeMode::Move, 0);
        //         self.anim_offset_time = inst_act.anim_move.duration * prev_ratio;

        //         self.smooth_move_start_speed =
        //             prev_mov.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step;
        //         self.root_motion.set_local_id(inst_act.anim_move.local_id, prev_ratio)?;
        //         return Ok(true);
        //     }
        //     else if prev_mov.mode == ActionMoveFreeMode::Start {
        //         let prev_start = &prev_mov.inst.starts[prev_mov.start_anim_idx as usize];
        //         let prev_adjusted_time = prev_mov.anim_time + prev_mov.anim_offset_time;
        //         let prev_x_ratio = ratio_warpping(
        //             prev_adjusted_time - prev_start.turn_in_place_end,
        //             prev_start.anim.duration - prev_start.turn_in_place_end,
        //         );

        //         if let Some((start_idx, start)) = inst_act.find_start_by_angle(0.0) {
        //             init_smooth(self, &prev_mov, ActionMoveFreeMode::Start, start_idx as u16);
        //             self.anim_offset_time =
        //                 start.turn_in_place_end + prev_x_ratio * (start.anim.duration - start.turn_in_place_end);

        //             self.smooth_move_start_speed =
        //                 prev_mov.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step;
        //             self.root_motion
        //                 .set_local_id(start.anim.local_id, start.anim.ratio_warpping(self.anim_offset_time))?;
        //             return Ok(true);
        //         }
        //     }
        //     else if prev_mov.mode == ActionMoveFreeMode::Stop {
        //         let prev_adjusted_time = prev_mov.anim_time + prev_mov.anim_offset_time;
        //         let prev_ratio = prev_mov
        //             .inst
        //             .calc_stop_phase(prev_mov.stop_anim_idx as usize, prev_adjusted_time);
        //         // log::info!(
        //         //     "calc_stop_phase stop_idx={} time={} phase={:?}",
        //         //     prev_mov.stop_anim_idx,
        //         //     prev_adjusted_time,
        //         //     prev_ratio
        //         // );
        //         let prev_ratio = ok_or!(prev_ratio; return Ok(false));

        //         init_smooth(self, &prev_mov, ActionMoveFreeMode::Move, 0);
        //         self.anim_offset_time = inst_act.anim_move.duration * prev_ratio;

        //         self.smooth_move_start_speed =
        //             prev_mov.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step;
        //         self.root_motion.set_local_id(inst_act.anim_move.local_id, prev_ratio)?;
        //         return Ok(true);
        //     }
        // }

        Ok(false)
    }

    // TODO: remove or fix this
    fn fade_update_impl(&mut self, ctxa: &mut ContextAction) -> XResult<()> {
        // match self.mode {
        //     ActionMoveFreeMode::Move => {
        //         self.anim_time += ctxa.time_step;
        //         if self.local_fade_in_weight < 1.0 {
        //             self.local_fade_in_weight = self
        //                 .inst
        //                 .anim_move
        //                 .fade_in_weight(self.local_fade_in_weight, ctxa.time_step);
        //         }
        //     }
        //     _ => {}
        // };
        Ok(())
    }

    fn collect_animation(&self, animations: &mut ArrayVec<StateActionAnimation, MAX_ACTION_ANIMATIONS>) {
        match self.mode {
            ActionMoveFreeMode::Start => {
                let anim = match self.inst.starts.get(self.start_anim_idx as usize) {
                    Some(start) => &start.anim,
                    None => &self.inst.anim_move,
                };
                let ratio = anim.ratio_saturating(self.anim_time);
                animations.push(StateActionAnimation::new_with_anim(anim, ratio, 1.0));
            }
            ActionMoveFreeMode::Move => {
                let ratio = self.inst.anim_move.ratio_warpping(self.anim_time);
                animations.push(StateActionAnimation::new_with_anim(&self.inst.anim_move, ratio, 1.0));
            }
            ActionMoveFreeMode::Turn => {
                let anim = match self.inst.turns.get(self.turn_anim_idx as usize) {
                    Some(turn) => &turn.anim,
                    None => &self.inst.anim_move,
                };
                let ratio = anim.ratio_saturating(self.anim_time);
                animations.push(StateActionAnimation::new_with_anim(anim, ratio, 1.0));
            }
            ActionMoveFreeMode::Stop1 => self.collect_stop1_animation(animations),
            ActionMoveFreeMode::Stop2 => self.collect_stop2_animation(animations),
        }
    }

    fn collect_stop1_animation(&self, animations: &mut ArrayVec<StateActionAnimation, MAX_ACTION_ANIMATIONS>) {
        let stop1 = self.inst.stops[self.stop_anim_idx as usize].unwrap_stop1();
        let prev_anim = match self.stop_prev_mode {
            ActionMoveFreeMode::Start => &self.inst.starts[self.start_anim_idx as usize].anim,
            ActionMoveFreeMode::Move => &self.inst.anim_move,
            _ => unreachable!(),
        };

        let weight = lerp(0.0, 1.0, (self.anim_time / stop1.anim.fade_in).min(1.0));
        let prev_weight = 1.0 - weight;

        if prev_weight > 0.0 {
            let prev_ratio = prev_anim.ratio_saturating(self.stop_prev_anim_time);
            animations.push(StateActionAnimation::new_with_anim(prev_anim, prev_ratio, prev_weight));
        }

        let ratio = stop1.anim.ratio_saturating(self.anim_time);
        animations.push(StateActionAnimation::new_with_anim(&stop1.anim, ratio, weight));
    }

    fn collect_stop2_animation(&self, animations: &mut ArrayVec<StateActionAnimation, MAX_ACTION_ANIMATIONS>) {
        let stop2 = self.inst.stops[self.stop_anim_idx as usize].unwrap_stop2();

        let tmp_r1 = (self.anim_time / stop2.prev_anim_time[1]).min(1.0);
        let tmp_r2 = 1.0 - (tmp_r1 - 1.0) * (tmp_r1 - 1.0);
        let mut prev_time = tmp_r2 * stop2.prev_anim_time[0] + self.stop_prev_anim_time;
        log::debug!(target:"#anim_debug", "tmp_r1: {}, tmp_r2: {}, prev_time: {}", tmp_r1, tmp_r2, prev_time);

        let prev_anim: &crate::instance::InstAnimation;
        if self.stop_prev_mode == ActionMoveFreeMode::Start {
            let anim_start = &self.inst.starts[self.start_anim_idx as usize].anim;
            if prev_time <= anim_start.duration {
                prev_anim = anim_start;
            }
            else {
                prev_anim = &self.inst.anim_move;
                prev_time -= anim_start.duration;
            }
        }
        else {
            debug_assert!(self.stop_prev_mode == ActionMoveFreeMode::Move);
            prev_anim = &self.inst.anim_move;
        }
        let prev_ratio = prev_anim.ratio_saturating(prev_time);

        let no_arm_weight = calc_fade_in(self.anim_time, stop2.no_arm_fade_in);
        let prev_no_arm_weight = 1.0 - no_arm_weight;

        let prev_arm_weight = calc_fade_out(self.anim_time, stop2.anim_stop.duration, stop2.arm_fade_out);
        let arm_weight = 1.0 - prev_arm_weight;

        animations.push(
            *StateActionAnimation::new_with_anim(prev_anim, prev_ratio, prev_no_arm_weight)
                .set_joint_weights_index(self.joint_weight_no_arm),
        );

        animations.push(
            *StateActionAnimation::new_with_anim(prev_anim, prev_ratio, prev_arm_weight)
                .set_joint_weights_index(self.joint_weight_arm)
                .set_reuse_layer_id(1),
        );

        let ratio = stop2.anim_stop.ratio_saturating(self.anim_time);
        animations.push(
            *StateActionAnimation::new_with_anim(&stop2.anim_stop, ratio, no_arm_weight)
                .set_joint_weights_index(self.joint_weight_no_arm),
        );

        animations.push(
            *StateActionAnimation::new_with_anim(&stop2.anim_stop, ratio, arm_weight)
                .set_joint_weights_index(self.joint_weight_arm)
                .set_reuse_layer_id(2),
        );

        if let Some(anim_arm_additive) = &stop2.anim_arm_additive {
            let weight = calc_fade_inout(self.anim_time, stop2.anim_stop.duration, stop2.arm_additive_fade_inout);
            animations.push(
                *StateActionAnimation::new_with_anim(anim_arm_additive, 1.0, weight)
                    .set_joint_weights_index(self.joint_weight_arm)
                    .set_additive_blending(true),
            );
        }
    }

    pub fn smooth_to_dodge(&self) -> bool {
        if self.status != LogicActionStatus::Running {
            return false;
        }
        match self.mode {
            ActionMoveFreeMode::Start => {
                let start = &self.inst.starts[self.start_anim_idx as usize];
                self.anim_time > start.quick_stop_end
            }
            ActionMoveFreeMode::Move => true,
            ActionMoveFreeMode::Turn => false,
            ActionMoveFreeMode::Stop1 => false,
            ActionMoveFreeMode::Stop2 => false,
        }
    }
}

// #[cfg(test)]
// mod tests {
//     use super::*;
//     use crate::consts::{DEFAULT_TOWARD_DIR_3D, SPF};
//     use crate::logic::action::base::LogicActionStatus;
//     use crate::logic::action::test_utils::*;
//     use crate::utils::tests::FrameTicker;
//     use crate::utils::{id, s2f, sb};
//     use approx::assert_ulps_eq;
//     use glam::{Quat, Vec3, Vec3A, Vec3Swizzles};

//     #[test]
//     fn test_state_rkyv() {
//         let mut raw_state = Box::new(StateActionMoveFree {
//             _base: StateActionBase::new(ActionType::Move, TmplType::ActionMoveFree),
//             mode: ActionMoveFreeMode::Move,
//             switch_time: 5.0,
//             anim_time: 10.0,
//         });
//         raw_state.id = 123;
//         raw_state.tmpl_id = id!("Action.Instance.Run/1A");
//         raw_state.status = LogicActionStatus::Activing;
//         raw_state.first_frame = 15;
//         raw_state.last_frame = 99;
//         raw_state.keep_level = 1;
//         raw_state.poise_level = 2;
//         raw_state.animations[0] = StateActionAnimation::new(sb!("move"), 1, false, false, false, 0.5, 0.5);

//         let state = test_state_action_rkyv(raw_state, ActionType::Move, TmplType::ActionMoveFree).unwrap();
//         let state = state.cast::<StateActionMoveFree>().unwrap();

//         assert_eq!(state.id, 123);
//         assert_eq!(state.tmpl_id, id!("Action.Instance.Run/1A"));
//         assert_eq!(state.status, LogicActionStatus::Activing);
//         assert_eq!(state.first_frame, 15);
//         assert_eq!(state.last_frame, 99);
//         assert_eq!(state.keep_level, 1);
//         assert_eq!(state.poise_level, 2);
//         assert_eq!(state.animations[0], StateActionAnimation::new(sb!("move"), 1, false, false, false, 0.5, 0.5));
//         assert_eq!(state.animations[1], StateActionAnimation::default());
//         assert_eq!(state.animations[2], StateActionAnimation::default());
//         assert_eq!(state.animations[3], StateActionAnimation::default());
//         assert_eq!(state.mode, ActionMoveFreeMode::Move);
//         assert_eq!(state.switch_time, 5.0);
//         assert_eq!(state.anim_time, 10.0);
//     }

//     fn new_move(tenv: &mut TestEnv) -> (LogicActionMoveFree, Rc<InstActionMoveFree>) {
//         let inst_act: Rc<InstActionMoveFree> = tenv
//             .inst_player
//             .find_action_by_id(id!("Action.Instance.Run/1A"))
//             .unwrap();
//         let logic_act = LogicActionMoveFree::new(&mut tenv.context_update(), inst_act.clone()).unwrap();
//         (logic_act, inst_act)
//     }

//     static RUN_OZZ: &str = "Girl_Run_Empty";

//     #[test]
//     fn test_logic_new() {
//         let mut tenv = TestEnv::new().unwrap();
//         let logic_move = new_move(&mut tenv).0;

//         assert_eq!(logic_move.tmpl_id(), id!("Action.Instance.Run/1A"));
//         assert!(logic_move.is_starting());
//         assert_eq!(logic_move.first_frame, 0);
//         assert_eq!(logic_move.last_frame, u32::MAX);
//         assert_eq!(logic_move.fade_in_weight, 0.0);
//         assert_ulps_eq!(logic_move.yam_ang_vel, FRAC_PI_2 / 0.4);
//         assert_ulps_eq!(logic_move.turn_ang_vel, PI / 1.0);
//         assert_eq!(logic_move.turn_threshold_cos, -1.0);
//         assert_eq!(logic_move.mode, ActionMoveFreeMode::Start);
//         assert_eq!(logic_move.switch_time, 0.0);
//         assert_eq!(logic_move.anim_time, 0.0);
//     }

//     #[test]
//     fn test_logic_first_update() {
//         let mut tenv = TestEnv::new().unwrap();

//         {
//             let (mut logic_move, inst_move) = new_move(&mut tenv);
//             let (mut ctx, mut ctxa) = tenv.contexts(true);
//             ctxa.input_vars.optimized_device_move.moving = true;
//             ctxa.input_vars.optimized_device_move.direction = Vec2::NEG_Y;

//             logic_move.start(&mut ctx, &mut ctxa).unwrap();
//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             assert!(logic_move.is_running());
//             assert_eq!(logic_move.mode, ActionMoveFreeMode::Move);
//             assert_eq!(logic_move.anim_time, 0.0);
//             assert_eq!(ret.state.fade_in_weight, SPF / inst_move.anim_move.fade_in);
//             assert_eq!(ret.state.animations[0].animation_id, ANIME_MOVE_ID);
//             assert_eq!(ret.state.animations[0].files, RUN_OZZ);
//             assert_eq!(ret.state.animations[0].ratio, 0.0);
//             assert_eq!(ret.state.animations[0].weight, 1.0);
//         }

//         {
//             let (mut logic_move, inst_move) = new_move(&mut tenv);
//             let (mut ctx, mut ctxa) = tenv.contexts(true);
//             ctxa.input_vars.optimized_device_move.moving = true;
//             ctxa.input_vars.optimized_device_move.direction = Vec2::Y;

//             logic_move.start(&mut ctx, &mut ctxa).unwrap();
//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             assert!(logic_move.is_running());
//             assert_eq!(logic_move.mode, ActionMoveFreeMode::Start);
//             assert_eq!(logic_move.anim_time, 0.0);
//             assert_eq!(ret.state.fade_in_weight, SPF / inst_move.anim_move.fade_in);
//             assert_eq!(ret.state.animations[0].animation_id, ANIME_MOVE_ID);
//             assert_eq!(ret.state.animations[0].files, RUN_OZZ);
//             assert_eq!(ret.state.animations[0].ratio, 0.0);
//             assert_eq!(ret.state.animations[0].weight, 1.0);
//         }
//     }

//     #[test]
//     fn test_logic_start() {
//         let mut tenv = TestEnv::new().unwrap();
//         let (mut logic_move, inst_move) = new_move(&mut tenv);

//         let (mut ctx, mut ctxa) = tenv.contexts(true);
//         logic_move.start(&mut ctx, &mut ctxa).unwrap();
//         for ft in FrameTicker::new(0..s2f(0.4)) {
//             let (mut ctx, mut ctxa) = tenv.contexts(true);
//             ctxa.input_vars.optimized_device_move.moving = true;
//             ctxa.input_vars.optimized_device_move.direction = Vec2::X;

//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             assert!(logic_move.is_running());
//             assert_eq!(logic_move.mode, ft.or_last(ActionMoveFreeMode::Start, ActionMoveFreeMode::Move));
//             assert_eq!(logic_move.anim_time, ft.time);

//             assert_ulps_eq!(ret.state.fade_in_weight, inst_move.anim_move.fade_in_weight(ft.time(1)));
//             assert_eq!(ret.state.animations[0].animation_id, ANIME_MOVE_ID);
//             assert_eq!(ret.state.animations[0].files, RUN_OZZ);
//             assert_ulps_eq!(ret.state.animations[0].ratio, ft.time / inst_move.anim_move.duration);
//             assert_eq!(ret.state.animations[0].weight, 1.0);

//             let rot = ft.or_last(
//                 Quat::from_rotation_y(logic_move.yam_ang_vel * ft.time(1)),
//                 Quat::from_rotation_y(FRAC_PI_2),
//             );
//             assert_ulps_eq!(ret.new_direction.unwrap(), (rot * Vec3::Z).xz(),);
//             assert_ulps_eq!(
//                 ret.new_velocity.unwrap(),
//                 ft.or_last(Vec3A::ZERO, Vec3A::new(5.0, 0.0, 0.0))
//             );
//             tenv.chara_phy.set_direction(ret.new_direction.unwrap());
//         }
//     }

//     #[test]
//     fn test_logic_move_forward() {
//         let mut tenv = TestEnv::new().unwrap();
//         let (mut logic_move, inst_move) = new_move(&mut tenv);

//         let (mut ctx, mut ctxa) = tenv.contexts(false);
//         logic_move.start(&mut ctx, &mut ctxa).unwrap();
//         for ft in FrameTicker::new(0..3) {
//             let (mut ctx, mut ctxa) = tenv.contexts(false);
//             ctxa.input_vars.optimized_device_move.moving = true;
//             ctxa.input_vars.optimized_device_move.direction = Vec2::NEG_Y;

//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             assert!(logic_move.is_running());
//             assert_eq!(logic_move.mode, ActionMoveFreeMode::Move);
//             assert_eq!(logic_move.anim_time, ft.time);

//             assert_eq!(ret.state.fade_in_weight, 1.0);
//             assert_eq!(ret.state.animations[0].animation_id, ANIME_MOVE_ID);
//             assert_eq!(ret.state.animations[0].files, RUN_OZZ);
//             assert_eq!(ret.state.animations[0].ratio, ft.time / inst_move.anim_move.duration);
//             assert_eq!(ret.state.animations[0].weight, 1.0);

//             assert_ulps_eq!(ret.new_direction.unwrap(), Vec2::Y);
//             assert_ulps_eq!(ret.new_velocity.unwrap(), Vec3A::new(0.0, 0.0, 5.0));
//             tenv.chara_phy.set_direction(ret.new_direction.unwrap());
//         }
//     }

//     #[test]
//     fn test_logic_move_yam() {
//         let mut tenv = TestEnv::new().unwrap();
//         let (mut logic_move, inst_move) = new_move(&mut tenv);
//         let (mut ctx, mut ctxa) = tenv.contexts(false);
//         ctxa.input_vars.optimized_device_move.moving = true;
//         ctxa.input_vars.optimized_device_move.direction = Vec2::NEG_Y;
//         logic_move.start(&mut ctx, &mut ctxa).unwrap();
//         logic_move.update(&mut ctx, &mut ctxa).unwrap();

//         for ft in FrameTicker::new(0..s2f(0.4)) {
//             let (mut ctx, mut ctxa) = tenv.contexts(false);
//             ctxa.input_vars.optimized_device_move.moving = true;
//             ctxa.input_vars.optimized_device_move.direction = Vec2::NEG_X;

//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             assert!(logic_move.is_running());
//             assert_eq!(logic_move.mode, ActionMoveFreeMode::Move);
//             assert_eq!(logic_move.anim_time, ft.time(1));

//             assert_eq!(ret.state.fade_in_weight, 1.0);
//             assert_eq!(ret.state.animations[0].animation_id, ANIME_MOVE_ID);
//             assert_eq!(ret.state.animations[0].files, RUN_OZZ);
//             assert_eq!(ret.state.animations[0].ratio, ft.time(1) / inst_move.anim_move.duration);
//             assert_eq!(ret.state.animations[0].weight, 1.0);

//             let rot = ft.or_last(
//                 Quat::from_axis_angle(Vec3::Y, -logic_move.yam_ang_vel * ft.time(1)),
//                 Quat::from_rotation_y(-FRAC_PI_2),
//             );
//             assert_ulps_eq!(ret.new_direction.unwrap(), (rot * Vec3::Z).xz(),);
//             assert_ulps_eq!(ret.new_velocity.unwrap(), rot * Vec3A::new(0.0, 0.0, 5.0));
//             tenv.chara_phy.set_direction(ret.new_direction.unwrap());
//         }
//     }

//     #[test]
//     fn test_logic_move_turn() {}

//     #[test]
//     fn test_logic_move_stop() {
//         let mut tenv = TestEnv::new().unwrap();
//         let mut logic_move = new_move(&mut tenv).0;
//         let (mut ctx, mut ctxa) = tenv.contexts(false);
//         logic_move.start(&mut ctx, &mut ctxa).unwrap();

//         for ft in FrameTicker::new(0..10) {
//             let (mut ctx, mut ctxa) = tenv.contexts(false);
//             if !ft.last {
//                 ctxa.input_vars.optimized_device_move.moving = true;
//                 ctxa.input_vars.optimized_device_move.direction = Vec2::NEG_X;
//             } else {
//                 ctxa.input_vars.optimized_device_move.moving = false;
//                 ctxa.input_vars.optimized_device_move.direction = Vec2::ZERO;
//             }

//             let ret = logic_move.update(&mut ctx, &mut ctxa).unwrap();
//             if !ft.last {
//                 assert!(logic_move.is_running());
//             } else {
//                 assert!(logic_move.is_stopping());
//             }
//             assert!(ret.derive_keeping.is_none());
//         }
//     }
// }
