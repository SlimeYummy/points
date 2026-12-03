use critical_point_macros::csharp_out;
use glam::Vec3Swizzles;
use glam_ext::Vec2xz;
use std::rc::Rc;

use crate::animation::JointWeightsTable;
use crate::consts::EMPTY_JOINT_WEIGHT_INDEX;
use crate::input::{RefInputEventQueue, WorldMoveState};
use crate::instance::InstActionDodge;
use crate::logic::action::base::{
    ActionStartArgs, ActionStartReturn, ActionUpdateReturn, ContextAction, LogicActionAny, LogicActionBase,
    StateActionAnimation, StateActionAny, StateActionBase, impl_state_action,
};
use crate::logic::action::root_motion::{LogicRootMotion, StateRootMotion};
use crate::logic::game::ContextUpdateEx;
use crate::utils::{ActionType, Castable, XResult, extend, loose_ge, strict_lt, update_fade_in, xresf};

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateActionDodge {
    pub _base: StateActionBase,
    pub anim_time: f32,
    pub prev_smooth: bool,
    pub prev_speed: f32,
    pub move_dir: Vec2xz,
    pub root_motion: StateRootMotion,
}

extend!(StateActionDodge, StateActionBase);
impl_state_action!(StateActionDodge, Dodge, "Dodge");

#[repr(C)]
#[derive(Debug)]
pub(crate) struct LogicActionDodge {
    _base: LogicActionBase,
    inst: Rc<InstActionDodge>,
    player_inputs: Option<RefInputEventQueue>,
    joint_weight_no_leg: u8,
    joint_weight_leg: u8,

    anim_time: f32,
    prev_smooth: bool,
    prev_speed: f32,
    move_dir: Vec2xz,
    root_motion: LogicRootMotion,
}

extend!(LogicActionDodge, LogicActionBase);

impl LogicActionDodge {
    pub fn new(
        ctx: &mut ContextUpdateEx,
        inst_act: Rc<InstActionDodge>,
        jwt: Option<Rc<JointWeightsTable>>,
    ) -> XResult<LogicActionDodge> {
        Ok(LogicActionDodge {
            _base: LogicActionBase {
                keep_level: inst_act.keep_levels.dodge,
                ..LogicActionBase::new(ctx.identity.gen_action_id(), inst_act.clone())
            },
            inst: inst_act.clone(),
            player_inputs: None,
            joint_weight_no_leg: match jwt.as_ref() {
                Some(jwt) => jwt.get_index("NoLeg"),
                None => EMPTY_JOINT_WEIGHT_INDEX,
            },
            joint_weight_leg: match jwt.as_ref() {
                Some(jwt) => jwt.get_index("Leg"),
                None => EMPTY_JOINT_WEIGHT_INDEX,
            },

            anim_time: 0.0,
            prev_smooth: false,
            prev_speed: 0.0,
            move_dir: Vec2xz::ZERO,
            root_motion: LogicRootMotion::new(ctx, &inst_act.anim_dodge, 0.0)?,
        })
    }
}

unsafe impl LogicActionAny for LogicActionDodge {
    #[inline]
    fn typ(&self) -> ActionType {
        ActionType::Dodge
    }

    fn restore(&mut self, state: &(dyn StateActionAny + 'static)) -> XResult<()> {
        if state.id != self._base.id {
            return xresf!(LogicIDMismatch; "state.id={}, self.id={}", state.id, self._base.id);
        }
        let state = state.cast::<StateActionDodge>()?;

        self._base.restore(&state._base);
        self.anim_time = state.anim_time;
        self.prev_smooth = state.prev_smooth;
        self.prev_speed = state.prev_speed;
        self.move_dir = state.move_dir;
        self.root_motion.restore(&state.root_motion);
        Ok(())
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

        // Smoothly switch from the move actions in smooth_move_froms, otherwise dodge directly.
        let smooth = args
            .prev_action
            .map(|act| self.inst.smooth_move_froms.contains(&act.tmpl_id()))
            .unwrap_or(false);
        if smooth {
            self.prev_smooth = true;
            self.prev_speed = ctxa.chara_phy.velocity_xz().length();
            self.fade_in_weight = 0.0;
        }
        else {
            self.prev_smooth = true;
            self.prev_speed = 0.0;
            self.fade_in_weight = 1.0;
        }

        self.anim_time = 0.0;
        self.keep_level = self.inst.keep_levels.dodge;

        let world_move = match &self.player_inputs {
            Some(player_inputs) => player_inputs.borrow().last_variables()?.world_move(),
            None => WorldMoveState::default(),
        };
        let chara_dir = ctxa.chara_phy.direction_xz();
        self.move_dir = world_move.move_dir().unwrap_or(chara_dir);

        Ok(ActionStartReturn::new())
    }

    fn update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<ActionUpdateReturn> {
        self._base.update(ctx, ctxa)?;

        let inst = self.inst.clone();

        self.anim_time = (self.anim_time + ctxa.time_step).clamp(0.0, inst.anim_dodge.duration);

        if loose_ge!(self.anim_time, inst.derive_times.normal) {
            self.keep_level = inst.keep_levels.normal;
        }
        else if loose_ge!(self.anim_time, inst.derive_times.quick) {
            self.keep_level = inst.keep_levels.quick;
        }
        else {
            self.keep_level = inst.keep_levels.dodge;
        }

        self.root_motion
            .update(inst.anim_dodge.ratio_saturating(self.anim_time))?;

        let mut ret = ActionUpdateReturn::new(self.move_dir);
        let speed = self.root_motion.position_delta().xz().length() * ctxa.frac_1_time_step;
        if strict_lt!(self.anim_time, inst.smooth_speed_duration) {
            ret.set_velocity_2d(self.move_dir * speed.max(self.prev_speed));
        }
        else {
            ret.set_velocity_2d(self.move_dir * speed);
        }

        if inst.dodge_time.contains(self.anim_time) {
            ret.dodge_active = true;
        }

        // ret.new_gravity = loose_le!(self.root_motion.position().y, 0.0, 1e-3);

        if self.fade_in_weight < 1.0 {
            self.fade_in_weight = update_fade_in(self.fade_in_weight, ctxa.time_step, inst.smooth_no_leg_fade_in);
        }

        if loose_ge!(self.anim_time, inst.anim_dodge.duration) {
            self.stop(ctx, ctxa)?;
        }

        Ok(ret)
    }

    fn save(&self) -> Box<dyn StateActionAny> {
        let mut state = Box::new(StateActionDodge {
            _base: self._base.save(self.typ()),
            anim_time: self.anim_time,
            prev_smooth: self.prev_smooth,
            prev_speed: self.prev_speed,
            move_dir: self.move_dir,
            root_motion: self.root_motion.save(),
        });

        let ratio = self.inst.anim_dodge.ratio_saturating(self.anim_time);
        if self.fade_in_weight < 1.0 {
            state.fade_joint_weights_index = self.joint_weight_no_leg;
            state.animations.push(
                *StateActionAnimation::new_with_anim(&self.inst.anim_dodge, ratio, 1.0)
                    .set_joint_weights_index(self.joint_weight_no_leg),
            );
            state.animations.push(
                *StateActionAnimation::new_with_anim(&self.inst.anim_dodge, ratio, 1.0)
                    .set_joint_weights_index(self.joint_weight_leg)
                    .set_skip_fade_in(true)
                    .set_reuse_layer_id(1),
            );
        }
        else {
            state
                .animations
                .push(StateActionAnimation::new_with_anim(&self.inst.anim_dodge, ratio, 1.0));
        }
        state
    }
}
