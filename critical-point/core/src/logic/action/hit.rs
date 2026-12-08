use crate::animation::JointWeightsTable;
use crate::instance::InstActionHit;
use crate::logic::action::base::{
    ActionStartArgs, ActionStartReturn, ActionUpdateReturn, ContextAction, LogicActionAny, LogicActionBase,
    StateActionAnimation, StateActionAny, StateActionBase, impl_state_action,
};
use crate::logic::action::root_motion::{LogicMultiRootMotion, StateMultiRootMotion};
use crate::logic::game::ContextUpdateEx;
use crate::utils::{
    ActionType, Castable, XResult, extend, loose_ge, quat_from_default_toward_rot_y, ratio_warpping, xresf,
};
use critical_point_macros::{csharp_enum, csharp_out};
use std::fmt::Debug;
use std::rc::Rc;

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
pub enum ActionHitMode {
    BeHit,
    Down,
    Recovery,
}

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateActionHit {
    pub _base: StateActionBase,
    pub mode: ActionHitMode,
    pub be_hit_index0: u32,
    pub be_hit_index1: u32,
    pub be_hit_ratio: f32,
    pub be_hit_angle_diff: f32,
    pub anim_time: f32,
    pub current_rotation: f32,
    pub root_motion: StateMultiRootMotion,
}

extend!(StateActionHit, StateActionBase);
impl_state_action!(StateActionHit, Hit, "Hit");

#[repr(C)]
#[derive(Debug)]
pub(crate) struct LogicActionHit {
    _base: LogicActionBase,
    inst: Rc<InstActionHit>,
    mode: ActionHitMode,
    be_hit_index0: u32,
    be_hit_index1: u32,
    be_hit_ratio: f32,
    be_hit_angle_diff: f32,
    anim_time: f32,
    current_rotation: f32,
    root_motion: LogicMultiRootMotion,
}

extend!(LogicActionHit, LogicActionBase);

impl LogicActionHit {
    pub fn new(
        ctx: &mut ContextUpdateEx,
        inst_act: Rc<InstActionHit>,
        _jwt: Option<Rc<JointWeightsTable>>,
    ) -> XResult<LogicActionHit> {
        let root_motion =
            LogicMultiRootMotion::new_with_capacity(ctx, inst_act.animations(), inst_act.animations_count())?;

        Ok(LogicActionHit {
            _base: LogicActionBase {
                keep_level: inst_act.keep_level,
                poise_level: u16::MAX,
                ..LogicActionBase::new(ctx.identity.gen_action_id(), inst_act.clone())
            },
            inst: inst_act,
            mode: ActionHitMode::BeHit,
            be_hit_index0: u32::MAX,
            be_hit_index1: u32::MAX,
            be_hit_ratio: 1.0,
            be_hit_angle_diff: 0.0,
            anim_time: 0.0,
            current_rotation: 0.0,
            root_motion,
        })
    }
}

unsafe impl LogicActionAny for LogicActionHit {
    #[inline]
    fn typ(&self) -> ActionType {
        ActionType::Hit
    }

    fn restore(&mut self, state: &(dyn StateActionAny + 'static)) -> XResult<()> {
        if state.id != self._base.id {
            return xresf!(LogicIDMismatch; "state.id={}, self.id={}", state.id, self._base.id);
        }
        let state = state.cast::<StateActionHit>()?;

        self._base.restore(&state._base);
        self.mode = state.mode;
        self.be_hit_index0 = state.be_hit_index0;
        self.be_hit_index1 = state.be_hit_index1;
        self.be_hit_ratio = state.be_hit_ratio;
        self.be_hit_angle_diff = state.be_hit_angle_diff;
        self.anim_time = state.anim_time;
        self.current_rotation = state.current_rotation;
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

        let hit_dir = args.input_world_move_dir;
        debug_assert!(hit_dir.length_squared() > 1e-4, "hit_dir={:?}", hit_dir);
        let chara_dir = ctxa.chara_phy.direction_xz();
        let angle = chara_dir.angle_to(hit_dir);

        let inst = self.inst.clone();
        let res = inst.find_be_hit_by_angle(angle);
        self.be_hit_angle_diff = res.angle_diff;
        self.be_hit_index0 = res.index0;
        if inst.blend_be_hits {
            self.be_hit_index1 = res.index1;
            self.be_hit_ratio = res.ratio;
        }
        else {
            self.be_hit_index1 = u32::MAX;
            self.be_hit_ratio = 1.0;
        }
        // println!(
        //     "ActionHit start: chara_dir={:?}, hit_dir={:?}, be_hit_index0={}, be_hit_index1={}, be_hit_ratio={:.2}, be_hit_angle_diff={:.2}",
        //     chara_dir,
        //     hit_dir,
        //     self.be_hit_index0,
        //     self.be_hit_index1,
        //     self.be_hit_ratio,
        //     self.be_hit_angle_diff.to_degrees(),
        // );
        // if inst.blend_be_hits {
        //     println!("anim0={:?}, anim1={:?}", inst.be_hits[self.be_hit_index0 as usize].anim.files, inst.be_hits[self.be_hit_index1 as usize].anim.files);
        // } else {
        //     println!("anim={:?}", inst.be_hits[self.be_hit_index0 as usize].anim.files);
        // }

        self.mode = ActionHitMode::BeHit;
        self.anim_time = 0.0;
        self.current_rotation = ctxa.chara_phy.direction_xz().to_angle();

        let be_hit = &inst.be_hits[self.be_hit_index0 as usize];
        self.root_motion.set_local_id(be_hit.anim.local_id, 0.0)?;
        Ok(ActionStartReturn::new())
    }

    fn update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<ActionUpdateReturn> {
        self._base.update(ctx, ctxa)?;
        self.anim_time += ctxa.time_step;

        let mut ret = ActionUpdateReturn::new(ctxa.chara_phy.direction_xz());
        let mut stop = false;

        match self.mode {
            ActionHitMode::BeHit => {
                let be_hit = &self.inst.be_hits[self.be_hit_index0 as usize];

                self.root_motion.update(be_hit.anim.ratio_saturating(self.anim_time))?;

                let vel = self.root_motion.position_delta() * ctxa.frac_1_time_step;
                let rot = quat_from_default_toward_rot_y(self.current_rotation + self.be_hit_angle_diff);
                let rotated_vel = rot * vel;
                ret.set_velocity(rotated_vel);

                // let vel = self.root_motion.position_delta().xz() * ctxa.frac_1_time_step;
                // let vel_xz = Vec2xz::from(vel).rotate(self.be_hit_angle_diff);
                // ret.set_velocity_2d(vel_xz);

                if loose_ge!(self.anim_time, be_hit.anim.duration) {
                    // if self.inst.anim_down.is_some() {
                    //     self.mode = ActionHitMode::Down;
                    // }
                    // else if self.inst.anim_recovery.is_some() {
                    //     self.mode = ActionHitMode::Recovery;
                    // }
                    // else {
                    //     stop = true;
                    // }
                    stop = true;
                }
            }
            ActionHitMode::Down => {
                if loose_ge!(self.anim_time, self.inst.max_down_time) {
                    if self.inst.anim_recovery.is_some() {
                        self.mode = ActionHitMode::Recovery;
                    }
                    else {
                        stop = true;
                    }
                }
            }
            ActionHitMode::Recovery => {
                if let Some(anim_recovery) = &self.inst.anim_recovery {
                    if loose_ge!(self.anim_time, anim_recovery.duration) {
                        stop = true;
                    }
                }
                else {
                    debug_assert!(false, "Unexpected empty anim_recovery");
                    stop = true;
                }
            }
        }

        if stop {
            self.stop(ctx, ctxa)?;
        }

        // Update fade in time
        if self.fade_in_weight < 1.0 {
            if self.mode == ActionHitMode::BeHit {
                let be_hit = &self.inst.be_hits[self.be_hit_index0 as usize];
                self.fade_in_weight = be_hit.anim.fade_in_weight(self.fade_in_weight, ctxa.time_step);
            }
            else {
                self.fade_in_weight = 1.0
            }
        }

        Ok(ret)
    }

    fn save(&self) -> Box<dyn StateActionAny> {
        let mut state = Box::new(StateActionHit {
            _base: self._base.save(self.typ()),
            mode: self.mode,
            be_hit_index0: self.be_hit_index0,
            be_hit_index1: self.be_hit_index1,
            be_hit_ratio: self.be_hit_ratio,
            be_hit_angle_diff: self.be_hit_angle_diff,
            anim_time: self.anim_time,
            current_rotation: self.current_rotation,
            root_motion: self.root_motion.save(),
        });

        match self.mode {
            ActionHitMode::BeHit => {
                let be_hit0 = &self.inst.be_hits[self.be_hit_index0 as usize];
                let ratio = ratio_warpping(self.anim_time, be_hit0.anim.duration);
                state.animations.push(StateActionAnimation::new_with_anim(
                    &be_hit0.anim,
                    ratio,
                    self.be_hit_ratio,
                ));
                if self.be_hit_index1 != u32::MAX {
                    let be_hit1 = &self.inst.be_hits[self.be_hit_index1 as usize];
                    state.animations.push(StateActionAnimation::new_with_anim(
                        &be_hit1.anim,
                        ratio,
                        1.0 - self.be_hit_ratio,
                    ));
                }
            }
            ActionHitMode::Down => {
                if let Some(anim) = &self.inst.anim_down {
                    let ratio = ratio_warpping(self.anim_time, anim.duration);
                    state
                        .animations
                        .push(StateActionAnimation::new_with_anim(anim, ratio, 1.0));
                }
            }
            ActionHitMode::Recovery => {
                if let Some(anim) = &self.inst.anim_recovery {
                    let ratio = ratio_warpping(self.anim_time, anim.duration);
                    state
                        .animations
                        .push(StateActionAnimation::new_with_anim(anim, ratio, 1.0));
                }
            }
        }

        state.fade_in_weight = self.fade_in_weight;
        state
    }
}
