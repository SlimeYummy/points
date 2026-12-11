use critical_point_macros::{csharp_out, wasm_struct};
use std::ops::{Deref, DerefMut};
use std::rc::Rc;

use crate::instance::InstCharacter;
use crate::logic::action::LogicActionAny;
use crate::logic::ai_task::LogicAiTaskAny;
use crate::logic::game::{ContextHitUpdate, ContextRestore, ContextUpdateEx, HitCharacterEvent};
use crate::logic::physics::PhyHitCharacterEvent;
use crate::script::WsBox;
use crate::utils::{BeHitResponse, NumID, TimeRange, XResult, cf2s, ifelse};

#[repr(C)]
#[wasm_struct(28, 4)]
#[derive(Debug)]
pub(crate) struct WsCharaValue {
    pub chara_id: NumID,
    pub is_player: bool,
    // pub ai_keep_level: u16,
    // pub action_keep_level: u16,
    pub time_speed: f32,
    pub poise_level: u16,
    pub dodge_active: bool,
    pub hit_lag_time: TimeRange,
    pub is_ai_idle: bool,
}

#[repr(C)]
#[csharp_out(Value)]
#[derive(
    Debug, Default, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[rkyv(derive(Debug))]
pub struct StateCharaValue {
    pub time_speed: f32,
    pub poise_level: u16,
    pub dodge_active: bool,
    pub hit_lag_time: TimeRange,
}

#[derive(Debug)]
pub(crate) struct LogicCharaValue {
    chara_id: NumID,
    inst_chara: Rc<InstCharacter>,

    ws: WsBox<WsCharaValue>,
}

impl Deref for LogicCharaValue {
    type Target = WsCharaValue;

    #[inline]
    fn deref(&self) -> &Self::Target {
        self.ws.as_ref()
    }
}

impl DerefMut for LogicCharaValue {
    #[inline]
    fn deref_mut(&mut self) -> &mut Self::Target {
        self.ws.as_mut()
    }
}

impl LogicCharaValue {
    pub(crate) fn new(ctx: &mut ContextUpdateEx, chara_id: NumID, inst_chara: Rc<InstCharacter>) -> LogicCharaValue {
        LogicCharaValue {
            chara_id,
            inst_chara: inst_chara.clone(),
            ws: WsBox::new_in(
                WsCharaValue {
                    chara_id,
                    is_player: inst_chara.is_player,
                    // ai_keep_level: 0,
                    // action_keep_level: 0,
                    time_speed: 1.0,
                    poise_level: 0,
                    dodge_active: false,
                    hit_lag_time: TimeRange::EMPTY,
                    is_ai_idle: false,
                },
                ctx.script.alloc(),
            ),
        }
    }

    pub(crate) fn state(&self) -> StateCharaValue {
        StateCharaValue {
            time_speed: self.time_speed,
            poise_level: self.poise_level,
            dodge_active: self.dodge_active,
            hit_lag_time: self.hit_lag_time,
        }
    }

    pub(crate) fn restore(&mut self, _ctx: &ContextRestore, state: &StateCharaValue) -> XResult<()> {
        self.time_speed = state.time_speed;
        self.poise_level = state.poise_level;
        self.dodge_active = state.dodge_active;
        self.hit_lag_time = state.hit_lag_time;
        Ok(())
    }

    pub(crate) fn init(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        Ok(())
    }

    pub(crate) fn update(&mut self, ctx: &mut ContextUpdateEx) -> XResult<()> {
        if !self.hit_lag_time.contains(ctx.time.time) {
            self.hit_lag_time = TimeRange::EMPTY;
        }

        self.time_speed = ifelse!(self.hit_lag_time().contains(ctx.time.time), 0.0, 1.0);
        Ok(())
    }

    pub(crate) fn before_hit(
        &mut self,
        dst_chara_val: &mut LogicCharaValue,
        ctx: &mut ContextHitUpdate<HitCharacterEvent>,
        phy_event: &PhyHitCharacterEvent,
    ) -> XResult<()> {
        if ctx.event.be_hit_response == BeHitResponse::Injure {
            self.hit_lag_time = TimeRange::new(ctx.time, ctx.time + cf2s(10));
        }

        Ok(())
    }

    pub(crate) fn on_hit(
        &self,
        dst_val: &mut LogicCharaValue,
        ctx: &mut ContextHitUpdate<HitCharacterEvent>,
    ) -> XResult<()> {
        Ok(())
    }

    pub(crate) fn after_hit(
        &self,
        dst_val: &mut LogicCharaValue,
        ctx: &mut ContextHitUpdate<HitCharacterEvent>,
    ) -> XResult<()> {
        Ok(())
    }

    #[inline]
    pub(crate) fn id(&self) -> NumID {
        self.chara_id
    }

    #[inline]
    pub(crate) fn ws(&self) -> &WsBox<WsCharaValue> {
        &self.ws
    }

    #[inline]
    pub(crate) fn time_speed(&self) -> f32 {
        self.time_speed
    }

    #[inline]
    pub(crate) fn hit_lag_time(&self) -> TimeRange {
        self.hit_lag_time
    }
}
