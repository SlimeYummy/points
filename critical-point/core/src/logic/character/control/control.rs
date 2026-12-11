use critical_point_macros::{csharp_out, wasm_struct};
use glam::Vec3A;
use glam_ext::{Transform3A, Vec2xz};
use std::collections::hash_map::Entry;
use std::mem;
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::animation::{AnimationFileMeta, Animator, HitMotionSampler};
use crate::consts::{DEFAULT_TOWARD_DIR_2D, MAX_ACTION_ANIMATIONS};
use crate::input::RefInputEventQueue;
use crate::instance::{InstActionAny, InstActionIdle, InstAiBrain, InstAiRoutine, InstCharacter};
use crate::logic::action::{DeriveKeeping, LogicActionAny, StateActionAny};
use crate::logic::ai_task::{AiBrainThinking, AiTaskReturn, LogicAiTaskAny, WsAiDo};
use crate::logic::character::physics::LogicCharaPhysics;
use crate::logic::character::value::LogicCharaValue;
use crate::logic::game::{ContextRestore, ContextUpdateEx};
use crate::logic::script::{WsFuncAiBrainExecute, WsFuncAnyPredicates};
use crate::script::{WsBox, WsVec};
use crate::utils::{
    AiIntention, CustomEvent, DtHashMap, HistoryQueue, NumID, TmplID, VirtualInput, VirtualKey, XResult, xerr, xres,
};

const DEFAULT_ACTION_QUEUE_CAP: usize = 8;

#[repr(C)]
#[csharp_out(Value)]
#[derive(
    Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[rkyv(derive(Debug))]
pub struct StateCharaControl {
    pub input_cursor_id: u64,
    pub derive_keeping: DeriveKeeping,
    pub action_changed: bool,
    pub animation_changed: bool,
    pub current_routine: TmplID,
    pub current_routine_exec: u32,
    pub target_chara: NumID,
}

#[repr(C)]
#[wasm_struct(40, 4)]
#[derive(Debug, Default)]
pub(crate) struct WsCharaControl {
    pub current_action: TmplID,
    pub current_task: TmplID,
    pub current_routine: TmplID,
    pub action_keep_level: u16,
    pub ai_intention: AiIntention,
}

#[derive(educe::Educe)]
#[educe(Debug)]
pub(crate) struct LogicCharaControl {
    pub(super) chara_id: NumID,
    pub(super) inst_chara: Rc<InstCharacter>,
    pub(super) inst_idle_action: Rc<InstActionIdle>,
    pub(super) inst_ai_brain: Option<Rc<InstAiBrain>>,
    pub(super) player_inputs: Option<RefInputEventQueue>,

    pub(super) action_queue: HistoryQueue<Box<dyn LogicActionAny>>,
    pub(super) input_cursor_id: u64,
    pub(super) derive_keeping: DeriveKeeping,
    pub(super) action_changed: bool,
    pub(super) animation_changed: bool,

    #[educe(Debug(ignore))]
    pub(super) ai_brain_execute: Option<WsFuncAiBrainExecute>,
    #[educe(Debug(ignore))]
    pub(super) chara_predicates: Option<WsFuncAnyPredicates>,
    pub(super) current_task: Option<Box<dyn LogicAiTaskAny>>,
    pub(super) current_routine: Option<Rc<InstAiRoutine>>,
    pub(super) current_routine_exec: u32,
    pub(super) target_chara: NumID,
    pub(super) aggro_last_time: f32,
    pub(super) ai_thinking: AiBrainThinking,
    pub(super) tmp_target_indexes: Vec<u32>,
    pub(super) tmp_ai_do_list: WsVec<WsAiDo>,

    pub(super) ws: WsBox<WsCharaControl>,
    pub(super) new_velocity: Vec3A,
    pub(super) new_direction: Vec2xz,
    pub(super) new_gravity: bool,
    pub(super) cache_action_states: Vec<Box<dyn StateActionAny>>,
    pub(super) action_events: Vec<CustomEvent>,

    pub(super) animator: Animator,
}

impl Deref for LogicCharaControl {
    type Target = WsCharaControl;

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.ws.as_ref()
    }
}

impl DerefMut for LogicCharaControl {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.ws.as_mut()
    }
}

impl LogicCharaControl {
    pub(crate) fn new(
        ctx: &mut ContextUpdateEx,
        chara_id: NumID,
        inst_chara: Rc<InstCharacter>,
        inst_ai_brain: Option<Rc<InstAiBrain>>,
        init_direction: Vec2xz,
    ) -> XResult<LogicCharaControl> {
        let skeleton = ctx.asset.load_skeleton(inst_chara.skeleton_files)?;
        let joint_weights_table = match inst_chara.joint_weights_table {
            true => Some(
                ctx.asset
                    .load_joint_weights_table_with(inst_chara.skeleton_files.clone(), &skeleton)?,
            ),
            false => None,
        };

        let inst_idle_action: Rc<InstActionIdle> = inst_chara
            .find_first_primary_action(&VirtualKey::Idle)
            .ok_or_else(|| xerr!(NotFound; "No idle action"))?;

        let mut ai_brain_execute = None;
        let mut chara_predicates = None;
        if let Some(brain) = inst_ai_brain.as_ref() {
            if brain.execute {
                ai_brain_execute = Some(ctx.script.get_ai_brain_execute(brain.tmpl_id)?);
            }
            if inst_chara.script_predicates {
                chara_predicates = Some(ctx.script.get_any_predicates(brain.character_npc)?);
            }
        }

        Ok(LogicCharaControl {
            chara_id,
            inst_chara,
            inst_idle_action,
            inst_ai_brain,
            player_inputs: None,

            action_queue: HistoryQueue::with_capacity(DEFAULT_ACTION_QUEUE_CAP),
            input_cursor_id: 0,
            derive_keeping: DeriveKeeping::default(),
            action_changed: false,
            animation_changed: false,

            ai_brain_execute,
            chara_predicates,
            current_task: None,
            current_routine: None,
            current_routine_exec: 0,
            target_chara: NumID::INVALID,
            aggro_last_time: 0.0,
            ai_thinking: AiBrainThinking::default(),
            tmp_target_indexes: Vec::with_capacity(16),
            tmp_ai_do_list: WsVec::with_capacity_in(64, ctx.script.alloc()),

            ws: WsBox::new_in(WsCharaControl::default(), ctx.script.alloc()),
            new_velocity: Vec3A::ZERO,
            new_direction: init_direction,
            new_gravity: true,
            cache_action_states: Vec::with_capacity(16),
            action_events: Vec::new(),

            animator: Animator::new(
                skeleton,
                joint_weights_table,
                DEFAULT_ACTION_QUEUE_CAP,
                MAX_ACTION_ANIMATIONS * 3,
            )?,
        })
    }

    #[inline]
    pub fn preload_assets(&self, ctx: &mut ContextUpdateEx) -> XResult<Vec<AnimationFileMeta>> {
        let mut animations = Vec::with_capacity(16);
        let mut animation_files = DtHashMap::default();

        for action in self.inst_chara.actions.values() {
            action.animations(&mut animations);
            for anime in animations.iter() {
                ctx.asset.load_animation(anime.files)?;
                if anime.root_motion {
                    ctx.asset.load_root_motion(anime.files)?;
                }
                if anime.weapon_control {
                    ctx.asset.load_weapon_control(anime.files)?;
                }
                match animation_files.entry(anime.files) {
                    Entry::Vacant(e) => {
                        e.insert(anime.file_meta());
                    }
                    Entry::Occupied(mut e) => {
                        e.get_mut().root_motion |= anime.root_motion;
                        e.get_mut().weapon_control |= anime.weapon_control;
                    }
                }
            }
            animations.clear();
        }
        Ok(animation_files.into_values().collect())
    }

    #[inline]
    pub(crate) fn init(
        &mut self,
        ctx: &mut ContextUpdateEx,
        chara_phy: &LogicCharaPhysics,
        chara_val: &LogicCharaValue,
    ) -> XResult<()> {
        if self.inst_chara.is_player {
            self.player_inputs = Some(ctx.input.player_inputs(self.chara_id)?);
        }

        let mut next_action = None;
        if !self.inst_chara.is_player {
            self.update_ai_target(ctx, chara_phy);
            let ai_ret = self.handle_ai_all(ctx, chara_phy, chara_val)?;
            next_action = NextAction::try_from_ai_return(&ai_ret);
        }
        self.handle_next_action(ctx, chara_phy, chara_val, next_action)?;

        self.collect_states_and_cleanup(ctx, chara_phy, None)?;
        Ok(())
    }

    #[inline]
    pub(crate) fn update(
        &mut self,
        ctx: &mut ContextUpdateEx,
        chara_phy: &LogicCharaPhysics,
        chara_val: &mut LogicCharaValue,
    ) -> XResult<()> {
        if self.action_queue.is_empty() {
            return xres!(Unexpected; "action queue empty");
        }

        let mut next_action = self.handle_hit_events(ctx, chara_phy)?;
        if self.inst_chara.is_player {
            next_action = self.handle_player_inputs(ctx, chara_phy, next_action)?;
        }
        else {
            self.update_ai_target(ctx, chara_phy);
            let ai_ret = self.handle_ai_all(ctx, chara_phy, chara_val)?;
            next_action = NextAction::try_from_ai_return(&ai_ret).or(next_action);
        }

        let previous_frame_state = self.handle_next_action(ctx, chara_phy, chara_val, next_action)?;

        self.update_current_actions(ctx, chara_phy, chara_val)?;

        self.collect_states_and_cleanup(ctx, chara_phy, previous_frame_state)?;
        Ok(())
    }

    pub fn restore(
        &mut self,
        ctx: &ContextRestore,
        state: &StateCharaControl,
        states: &[Box<dyn StateActionAny>],
    ) -> XResult<()> {
        self.input_cursor_id = state.input_cursor_id;
        self.derive_keeping = state.derive_keeping;
        self.action_changed = state.action_changed;
        self.animation_changed = state.animation_changed;

        let mut state_iter = states.iter();
        self.action_queue.restore_when(|act| {
            if act.last_frame < ctx.frame {
                Ok(-1)
            }
            else if act.first_frame > ctx.frame {
                return Ok(1);
            }
            else if let Some(state) = state_iter.next() {
                act.restore(state.as_ref())?;
                return Ok(0);
            }
            else {
                return xres!(LogicBadState; "states order");
            }
        })?;
        self.cache_action_states.clear();

        self.target_chara = state.target_chara;

        if state.current_routine.is_valid() {
            if self.current_routine.is_none() || self.current_routine.as_ref().unwrap().tmpl_id != state.current_routine
            {
                self.current_routine = self
                    .inst_ai_brain
                    .as_ref()
                    .and_then(|brain| brain.routines.get(&state.current_routine).cloned());
                if self.current_routine.is_none() {
                    log::warn!(
                        "chara_id={}, chara={}, style={}, routine={}, not found",
                        self.chara_id,
                        self.inst_chara.tmpl_character,
                        self.inst_chara.tmpl_style,
                        state.current_routine
                    );
                }
            }
        }
        else {
            self.current_routine = None;
        }
        self.current_routine_exec = state.current_routine_exec;

        if let Some(action) = self.action_queue.last() {
            self.ws.current_action = action.tmpl_id();
            self.ws.action_keep_level = action.keep_level;
        }
        else {
            self.ws.current_action = TmplID::INVALID;
            self.ws.action_keep_level = 0;
        }

        if let Some(task) = self.current_task.as_ref() {
            self.ws.current_task = task.inst.tmpl_id;
            self.ws.ai_intention = task.intention;
        }
        else {
            self.ws.current_task = TmplID::INVALID;
            self.ws.ai_intention = AiIntention::Idle;
        }

        self.ws.current_routine = state.current_routine;

        self.new_velocity = Vec3A::ZERO;
        self.new_direction = DEFAULT_TOWARD_DIR_2D;

        self.animator.restore(ctx.frame, states)?;
        Ok(())
    }

    pub(crate) fn apply_animations(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        let prev_ids = self.animator.action_animation_id();

        self.animator.discard(ctx.time.synced_frame);
        self.animator
            .update(ctx.time.frame, &self.cache_action_states, &mut ctx.asset)?;
        self.animator.animate()?;

        let current_ids = self.animator.action_animation_id();
        self.action_changed = prev_ids.0 != current_ids.0;
        self.animation_changed = prev_ids != current_ids;
        Ok(())
    }

    pub(crate) fn action_states(&self) -> XResult<&[Box<dyn StateActionAny>]> {
        if self.cache_action_states.is_empty() {
            return xres!(LogicBadState; "states already taken");
        }
        Ok(&self.cache_action_states)
    }

    pub(crate) fn take_states(&mut self) -> XResult<(StateCharaControl, Vec<Box<dyn StateActionAny>>)> {
        if self.cache_action_states.is_empty() {
            return xres!(LogicBadState; "states already taken");
        }
        Ok((
            StateCharaControl {
                input_cursor_id: self.input_cursor_id,
                current_routine: self
                    .current_routine
                    .as_ref()
                    .map(|r| r.tmpl_id)
                    .unwrap_or(TmplID::INVALID),
                current_routine_exec: self.current_routine_exec,
                derive_keeping: self.derive_keeping,
                action_changed: self.action_changed,
                animation_changed: self.animation_changed,
                target_chara: self.target_chara,
            },
            mem::take(&mut self.cache_action_states),
        ))
    }

    #[inline]
    pub(crate) fn id(&self) -> NumID {
        self.chara_id
    }

    #[inline]
    pub(crate) fn model_transforms(&self) -> &[Transform3A] {
        self.animator.model_transforms()
    }

    #[inline]
    pub(crate) fn new_velocity(&self) -> Vec3A {
        self.new_velocity
    }

    #[inline]
    pub(crate) fn new_direction(&self) -> Vec2xz {
        self.new_direction
    }

    #[inline]
    pub(crate) fn new_gravity(&self) -> bool {
        self.new_gravity
    }

    #[inline]
    pub(crate) fn action_changed(&self) -> bool {
        self.action_changed
    }

    #[inline]
    pub(crate) fn animation_changed(&self) -> bool {
        self.animation_changed
    }

    #[inline]
    pub(crate) fn current_action(&self) -> Option<&dyn LogicActionAny> {
        self.action_queue.last().map(|act| act.as_ref())
    }

    pub(crate) fn current_action_with_log(&self) -> Option<&dyn LogicActionAny> {
        match self.current_action() {
            Some(act) => Some(act),
            None => {
                log::warn!(
                    "chara_id={}, chara={}, style={}, current action is none",
                    self.chara_id,
                    self.inst_chara.tmpl_character,
                    self.inst_chara.tmpl_style,
                );
                None
            }
        }
    }

    #[inline]
    pub(crate) fn hit_motion_sampler(&self) -> Option<&HitMotionSampler> {
        self.animator.hit_motion_sampler()
    }

    pub(crate) fn hit_motion_sampler_with_log(&self) -> Option<&HitMotionSampler> {
        match self.hit_motion_sampler() {
            Some(sampler) => Some(sampler),
            None => {
                log::warn!(
                    "chara_id={}, chara={}, style={}, action={:?}, HitMotionSampler is none",
                    self.chara_id,
                    self.inst_chara.tmpl_character,
                    self.inst_chara.tmpl_style,
                    self.current_action().map(|act| act.tmpl_id())
                );
                None
            }
        }
    }

    #[inline]
    pub(crate) fn ai_thinking(&self) -> &AiBrainThinking {
        &self.ai_thinking
    }
}

#[derive(Debug, Clone)]
pub(super) struct NextAction {
    pub(super) action: Rc<dyn InstActionAny>,

    /// The input key triggers this action.
    pub(super) input_key: VirtualKey,

    /// The input direction triggers this action, in world space (not player space)).
    pub(super) input_world_move_dir: Vec2xz,
}

impl NextAction {
    #[inline]
    pub(super) fn new(action: Rc<dyn InstActionAny>, key: VirtualKey, world_move_dir: Vec2xz) -> NextAction {
        NextAction {
            action,
            input_key: key,
            input_world_move_dir: world_move_dir,
        }
    }

    #[inline]
    pub(super) fn new_from_input(action: Rc<dyn InstActionAny>, input: &VirtualInput) -> NextAction {
        NextAction {
            action,
            input_key: input.key,
            input_world_move_dir: input.world_move_dir,
        }
    }

    #[inline]
    pub(super) fn try_from_ai_return(ai_ret: &AiTaskReturn) -> Option<NextAction> {
        match &ai_ret.next_action {
            Some(action) => Some(NextAction {
                action: action.clone(),
                input_key: VirtualKey::None,
                input_world_move_dir: ai_ret.ai_move_dir,
            }),
            None => None,
        }
    }
}
