use critical_point_macros::csharp_out;
use glam::Vec3A;
use glam_ext::Vec2xz;
use std::rc::Rc;
use std::sync::Arc;

use crate::animation::AnimationFileMeta;
use crate::consts::DEFAULT_TOWARD_DIR_2D;
use crate::instance::InstCharacter;
use crate::logic::action::StateActionAny;
use crate::logic::base::{LogicAny, LogicType, StateBase, StateType, impl_state};
use crate::logic::character::{
    LogicCharaControl, LogicCharaPhysics, LogicCharaValue, StateCharaControl, StateCharaPhysics, StateCharaValue,
};
use crate::logic::game::{ContextHitGenerate, ContextRestore, ContextUpdateEx, HitCharacterEvent};
use crate::logic::physics::PhyHitCharacterEvent;
use crate::parameter::{ParamNpc, ParamPlayer};
use crate::template::{TmplCharacterNpc, TmplStyle};
use crate::utils::{NumID, Symbol, XResult, extend};

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateCharacterInit {
    pub _base: StateBase,
    pub is_player: bool,
    pub skeleton_files: Symbol,
    pub joint_weights_table: bool,
    pub animation_metas: Vec<AnimationFileMeta>,
    pub view_model: String,
    pub init_position: Vec3A,
    pub init_direction: Vec2xz,
}

extend!(StateCharacterInit, StateBase);

impl_state!(StateCharacterInit, Character, CharacterInit, "CharacterInit");

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateCharacterUpdate {
    pub _base: StateBase,
    pub control: StateCharaControl,
    pub physics: StateCharaPhysics,
    pub value: StateCharaValue,
    pub actions: Vec<Box<dyn StateActionAny>>,
}

extend!(StateCharacterUpdate, StateBase);

impl_state!(StateCharacterUpdate, Character, CharacterUpdate, "CharacterUpdate");

#[derive(Debug)]
pub struct LogicCharacter {
    id: NumID,
    spawn_frame: u32,
    death_frame: u32,
    inst: Rc<InstCharacter>,
    control: LogicCharaControl,
    physics: LogicCharaPhysics,
    value: LogicCharaValue,
}

impl LogicAny for LogicCharacter {
    #[inline]
    fn typ(&self) -> LogicType {
        LogicType::Character
    }

    #[inline]
    fn id(&self) -> NumID {
        self.id
    }

    #[inline]
    fn spawn_frame(&self) -> u32 {
        self.spawn_frame
    }

    #[inline]
    fn death_frame(&self) -> u32 {
        self.death_frame
    }
}

impl LogicCharacter {
    #[cfg(test)]
    pub(crate) fn new_test(id: NumID) -> Box<Self> {
        let mut chara = unsafe { std::mem::MaybeUninit::<LogicCharacter>::zeroed().assume_init() };
        chara.id = id;
        chara.death_frame = u32::MAX;
        Box::new(chara)
    }

    pub fn new_player(
        ctx: &mut ContextUpdateEx,
        param_player: &ParamPlayer,
    ) -> XResult<(Box<LogicCharacter>, Arc<StateCharacterInit>)> {
        let inst_chara = InstCharacter::new_player(&mut ctx.context_assemble(), param_player)?;
        let tmpl_style = ctx.tmpl_db.find_as::<TmplStyle>(param_player.style)?;

        Self::new_impl(
            ctx,
            inst_chara,
            &tmpl_style.view_model,
            param_player.position,
            param_player.direction.normalize_or(DEFAULT_TOWARD_DIR_2D),
        )
    }

    pub fn new_npc(
        ctx: &mut ContextUpdateEx,
        param_npc: &ParamNpc,
    ) -> XResult<(Box<LogicCharacter>, Arc<StateCharacterInit>)> {
        let inst_npc = InstCharacter::new_npc(&mut ctx.context_assemble(), param_npc)?;
        let tmpl_chara = ctx.tmpl_db.find_as::<TmplCharacterNpc>(param_npc.character)?;

        Self::new_impl(
            ctx,
            inst_npc,
            &tmpl_chara.view_model,
            param_npc.position,
            param_npc.direction.normalize_or(DEFAULT_TOWARD_DIR_2D),
        )
    }

    fn new_impl(
        ctx: &mut ContextUpdateEx,
        inst_chara: Rc<InstCharacter>,
        view_model: &str,
        init_position: Vec3A,
        init_direction: Vec2xz,
    ) -> XResult<(Box<LogicCharacter>, Arc<StateCharacterInit>)> {
        let id = if inst_chara.is_player {
            ctx.identity.gen_player_id()?
        }
        else {
            ctx.identity.gen_num_id()
        };
        let mut chara = Box::new(LogicCharacter {
            id: id,
            spawn_frame: ctx.time.frame,
            death_frame: u32::MAX,
            inst: inst_chara.clone(),
            control: LogicCharaControl::new(ctx, id, inst_chara.clone(), inst_chara.ai_brain.clone(), init_direction)?,
            physics: LogicCharaPhysics::new(ctx, id, inst_chara.clone(), init_position, init_direction)?,
            value: LogicCharaValue::new(ctx, id, inst_chara.clone()),
        });

        let animation_metas = chara.control.preload_assets(ctx)?;
        let state_init = Arc::new(StateCharacterInit {
            _base: StateBase::new(chara.id, StateType::CharacterInit, LogicType::Character),
            is_player: inst_chara.is_player,
            skeleton_files: inst_chara.skeleton_files.clone(),
            joint_weights_table: inst_chara.joint_weights_table,
            animation_metas,
            view_model: view_model.to_string(),
            init_position,
            init_direction,
        });

        chara.control.init(ctx, &chara.physics, &chara.value)?;
        chara.control.apply_animations(ctx)?;
        chara.physics.init(ctx, &chara.control)?;
        chara.value.init(ctx)?;
        Ok((chara, state_init))
    }

    pub fn state(&mut self) -> XResult<Box<StateCharacterUpdate>> {
        let (action, actions) = self.control.take_states()?;
        Ok(Box::new(StateCharacterUpdate {
            _base: StateBase::new(self.id, StateType::CharacterUpdate, LogicType::Character),
            control: action,
            physics: self.physics.state(),
            value: self.value.state(),
            actions,
        }))
    }

    pub fn restore(&mut self, ctx: &ContextRestore) -> XResult<()> {
        let state = ctx.find_as::<StateCharacterUpdate>(self.id)?;
        self.control.restore(ctx, &state.control, &state.actions)?;
        self.physics.restore(ctx, &state.physics)?;
        self.value.restore(ctx, &state.value)?;
        Ok(())
    }

    #[inline]
    pub fn update_control(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        self.control.update(ctx, &self.physics, &mut self.value)
    }

    #[inline]
    pub fn update_physics(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        self.control.apply_animations(ctx)?;
        self.physics.update(ctx, &self.control)
    }

    #[inline]
    pub fn update_value(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        self.value.update(ctx)
    }

    pub(crate) fn before_hit(
        &mut self,
        dst_chara: &mut LogicCharacter,
        ctx: &mut ContextHitGenerate<HitCharacterEvent>,
        phy_event: &PhyHitCharacterEvent,
    ) -> XResult<()> {
        let event_count = self.physics.detect_hits(
            ctx,
            &self.value,
            &mut dst_chara.physics,
            &dst_chara.value,
            &self.control,
            phy_event,
        )?;
        if event_count == 0 {
            return Ok(());
        }

        for count in (1..=event_count).rev() {
            let idx = ctx.events.len() - count;

            debug_assert_eq!(ctx.events[idx].src_chara_id, phy_event.src_chara_id);
            debug_assert_eq!(ctx.events[idx].dst_chara_id, phy_event.dst_chara_id);

            self.value
                .before_hit(&mut dst_chara.value, &mut ctx.context_update(idx), phy_event)?;
        }
        Ok(())
    }

    pub fn on_hit(&self) {}

    pub fn after_hit(&self) {}

    #[inline]
    pub(crate) fn is_player(&self) -> bool {
        self.inst.is_player
    }

    #[inline]
    pub(crate) fn control(&self) -> &LogicCharaControl {
        &self.control
    }

    #[inline]
    pub(crate) fn physics(&self) -> &LogicCharaPhysics {
        &self.physics
    }

    #[inline]
    pub(crate) fn value(&self) -> &LogicCharaValue {
        &self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::logic::action::StateActionIdle;
    use crate::logic::test_utils::*;
    use crate::utils::{Castable, id, sb};

    fn prepare_player(tenv: &mut TestEnv) -> (Box<LogicCharacter>, Arc<StateCharacterInit>) {
        let param_player = ParamPlayer {
            character: id!("Character.Instance^1"),
            style: id!("Style.Instance^1A"),
            level: 4,
            ..Default::default()
        };
        let mut ctx = tenv.context_update_ex();
        ctx.input.init(1).unwrap();
        let (logic_player, state_init) = LogicCharacter::new_player(&mut ctx, &param_player).unwrap();
        (logic_player, state_init)
    }

    #[test]
    fn test_logic_player_new() {
        let mut tenv = TestEnv::new().unwrap();
        let (mut logic_player, state_init) = prepare_player(&mut tenv);
        assert_eq!(logic_player.id, 100);
        assert_eq!(logic_player.inst.tmpl_character, id!("Character.Instance^1"));
        assert_eq!(logic_player.inst.tmpl_style, id!("Style.Instance^1A"));

        assert_eq!(state_init.id, 100);
        assert_eq!(state_init.skeleton_files, "Girl/Girl.*");
        assert_eq!(state_init.animation_metas.len(), 4);
        let excepted_files = [
            sb!("Girl/Idle_Empty"),
            sb!("Girl/Idle_Axe"),
            sb!("Girl/Run_Empty"),
            sb!("Girl/Attack_01A"),
        ];
        for file in excepted_files.iter() {
            assert!(state_init.animation_metas.iter().find(|f| f.files == *file).is_some());
        }

        let state_update = logic_player.state().unwrap();
        assert_eq!(state_update.id, 100);
        assert_eq!(state_update.actions.len(), 1);
        let state_act = state_update.actions[0].as_ref().cast::<StateActionIdle>().unwrap();
        assert_eq!(state_act.tmpl_id, id!("Action.Instance.Idle^1A"));
    }

    // #[test]
    // fn test_logic_player_update() {
    //     let mut tenv = TestEnv::new().unwrap();
    //     let (mut logic_player, _) = prepare_player(&mut tenv);
    //     // logic_player.update_hit(&mut tenv.context_update()).unwrap();
    //     logic_player.update_value(&mut tenv.context_update()).unwrap();
    //     logic_player.update_control(&mut tenv.context_update()).unwrap();
    //     logic_player.update_physics(&mut tenv.context_update()).unwrap();
    //     // logic_player.update_clean_up();
    //     let state_update = logic_player.state().unwrap();
    //     assert_eq!(state_update.id, 100);
    //     assert_eq!(state_update.actions.len(), 1);
    //     let state_act = state_update.actions[0].as_ref().cast::<StateActionIdle>().unwrap();
    //     assert_eq!(state_act.tmpl_id, id!("Action.Instance.Idle^1A"));
    // }
}
