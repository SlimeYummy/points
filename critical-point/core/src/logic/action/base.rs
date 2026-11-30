use approx::abs_diff_eq;
use critical_point_macros::{csharp_enum, csharp_out};
use glam::Vec3A;
use glam_ext::Vec2xz;
use std::alloc::Layout;
use std::any::Any;
use std::fmt::Debug;
use std::hint::unlikely;
use std::rc::Rc;

use crate::consts::{EMPTY_JOINT_WEIGHT_INDEX, INVALID_ACTION_ID, MAX_ACTION_ANIMATIONS, SPF};
use crate::instance::{InstActionAny, InstAnimation, InstCharacter};
use crate::logic::ai_task::AiBrainThinking;
use crate::logic::character::LogicCharaPhysics;
use crate::logic::game::ContextUpdateEx;
use crate::utils::{ActionType, ArrayVec, NumID, Symbol, TmplID, VirtualKey, XResult, interface, rkyv_self, xres};

//
// StateActionAnimation
//

const SAA_FLAG_WEAPON_CONTROL: u8 = 0x01;
const SAA_FLAG_HIT_MOTION: u8 = 0x02;
const SAA_FLAG_SHAPE_KEY: u8 = 0x04;
const SAA_FLAG_ADDITIVE_BLENDING: u8 = 0x08;
const SAA_FLAG_SKIP_FADE_IN: u8 = 0x10;

#[repr(C)]
#[csharp_out(Value, Partial)]
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    serde::Serialize,
    serde::Deserialize,
    rkyv::Archive,
    rkyv::Serialize,
    rkyv::Deserialize,
)]
#[rkyv(derive(Debug))]
pub struct StateActionAnimation {
    pub files: Symbol,
    pub animation_id: u16,
    pub flags: u8,
    pub reuse_layer_id: u8,
    pub ratio: f32,
    pub weight: f32,
    pub joint_weights_index: u8,
}

impl Default for StateActionAnimation {
    #[inline]
    fn default() -> Self {
        Self {
            files: Symbol::default(),
            animation_id: u16::MAX,
            flags: 0,
            ratio: 0.0,
            reuse_layer_id: 0,
            weight: 1.0,
            joint_weights_index: EMPTY_JOINT_WEIGHT_INDEX,
        }
    }
}

impl StateActionAnimation {
    #[inline]
    pub fn new(files: Symbol, animation_id: u16, ratio: f32, weight: f32) -> Self {
        StateActionAnimation {
            files,
            animation_id,
            flags: 0,
            ratio,
            reuse_layer_id: 0,
            weight,
            joint_weights_index: EMPTY_JOINT_WEIGHT_INDEX,
        }
    }

    #[inline]
    pub fn new_with_anim(inst: &InstAnimation, ratio: f32, weight: f32) -> Self {
        let mut flags = 0;
        if inst.weapon_control {
            flags |= SAA_FLAG_WEAPON_CONTROL;
        }
        if inst.hit_motion {
            flags |= SAA_FLAG_HIT_MOTION;
        }
        if inst.shape_key {
            flags |= SAA_FLAG_SHAPE_KEY;
        }
        if inst.additive_blending {
            flags |= SAA_FLAG_ADDITIVE_BLENDING;
        }
        StateActionAnimation {
            files: inst.files,
            animation_id: inst.local_id,
            flags,
            joint_weights_index: EMPTY_JOINT_WEIGHT_INDEX,
            ratio,
            weight,
            reuse_layer_id: 0,
        }
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }

    #[inline]
    pub fn weapon_control(&self) -> bool {
        self.flags & SAA_FLAG_WEAPON_CONTROL != 0
    }

    #[inline]
    pub fn set_weapon_control(&mut self, enabled: bool) -> &mut Self {
        if enabled {
            self.flags |= SAA_FLAG_WEAPON_CONTROL;
        }
        else {
            self.flags &= !SAA_FLAG_WEAPON_CONTROL;
        }
        self
    }

    #[inline]
    pub fn hit_motion(&self) -> bool {
        self.flags & SAA_FLAG_HIT_MOTION != 0
    }

    #[inline]
    pub fn set_hit_motion(&mut self, enabled: bool) -> &mut Self {
        if enabled {
            self.flags |= SAA_FLAG_HIT_MOTION;
        }
        else {
            self.flags &= !SAA_FLAG_HIT_MOTION;
        }
        self
    }

    #[inline]
    pub fn shape_key(&self) -> bool {
        self.flags & SAA_FLAG_SHAPE_KEY != 0
    }

    #[inline]
    pub fn set_shape_key(&mut self, enabled: bool) -> &mut Self {
        if enabled {
            self.flags |= SAA_FLAG_SHAPE_KEY;
        }
        else {
            self.flags &= !SAA_FLAG_SHAPE_KEY;
        }
        self
    }

    #[inline]
    pub fn additive_blending(&self) -> bool {
        self.flags & SAA_FLAG_ADDITIVE_BLENDING != 0
    }

    #[inline]
    pub fn set_additive_blending(&mut self, enabled: bool) -> &mut Self {
        if enabled {
            self.flags |= SAA_FLAG_ADDITIVE_BLENDING;
        }
        else {
            self.flags &= !SAA_FLAG_ADDITIVE_BLENDING;
        }
        self
    }

    #[inline]
    pub fn skip_fade_in(&self) -> bool {
        self.flags & SAA_FLAG_SKIP_FADE_IN != 0
    }

    #[inline]
    pub fn set_skip_fade_in(&mut self, enabled: bool) -> &mut Self {
        if enabled {
            self.flags |= SAA_FLAG_SKIP_FADE_IN;
        }
        else {
            self.flags &= !SAA_FLAG_SKIP_FADE_IN;
        }
        self
    }

    #[inline]
    pub fn set_joint_weights_index(&mut self, joint_weights_index: u8) -> &mut Self {
        self.joint_weights_index = joint_weights_index;
        self
    }

    #[inline]
    pub fn reuse_previous(&self) -> bool {
        self.reuse_layer_id != 0
    }

    #[inline]
    pub fn set_reuse_layer_id(&mut self, layer_id: u8) -> &mut Self {
        self.reuse_layer_id = layer_id;
        self
    }
}

//
// StateActionAny & StateActionBase
//

// Marks the action as belonging to the previous frame.
// Only used for the first frame of a new action, providing an interpolation starting point.
const SA_FLAG_PREVIOUS_FRAME: u8 = 0x1;

#[repr(C)]
#[csharp_out(Ref)]
#[derive(
    Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize,
)]
#[rkyv(derive(Debug))]
pub struct StateActionBase {
    pub tmpl_id: TmplID,
    pub id: u32,
    pub typ: ActionType,
    pub status: LogicActionStatus,
    pub flags: u8,
    pub first_frame: u32,
    pub last_frame: u32,
    pub fade_in_weight: f32,
    pub fade_joint_weights_index: u8,
    pub keep_level: u16,
    pub animations: ArrayVec<StateActionAnimation, MAX_ACTION_ANIMATIONS>,
}

interface!(StateActionAny, StateActionBase);

#[cfg(feature = "debug-print")]
impl Drop for StateActionBase {
    fn drop(&mut self) {
        log::debug!("StateActionBase::drop() id={} tmpl={}", self.id, self.tmpl_id);
    }
}

impl StateActionBase {
    pub fn new(typ: ActionType) -> StateActionBase {
        StateActionBase {
            tmpl_id: TmplID::default(),
            id: INVALID_ACTION_ID,
            typ,
            status: LogicActionStatus::Starting,
            flags: 0,
            first_frame: 0,
            last_frame: 0,
            fade_in_weight: 1.0,
            fade_joint_weights_index: EMPTY_JOINT_WEIGHT_INDEX,
            keep_level: 0,
            animations: Default::default(),
        }
    }

    #[inline]
    pub fn set_previous_frame(&mut self, previous_frame: bool) {
        if previous_frame {
            self.flags |= SA_FLAG_PREVIOUS_FRAME;
        }
        else {
            self.flags &= !SA_FLAG_PREVIOUS_FRAME;
        }
    }

    #[inline]
    pub fn previous_frame(&self) -> bool {
        self.flags & SA_FLAG_PREVIOUS_FRAME != 0
    }
}

#[typetag::serde(tag = "T")]
pub unsafe trait StateActionAny
where
    Self: Debug + Any + Send + Sync,
{
    fn id(&self) -> u32;
    fn typ(&self) -> ActionType;
    fn layout(&self) -> Layout;
}

pub trait ArchivedStateActionAny: Debug + Any {
    fn id(&self) -> u32;
    fn typ(&self) -> ActionType;
}

#[repr(transparent)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, rkyv::Portable)]
pub struct StateActionAnyMetadata(rkyv::primitive::ArchivedU16);

impl Default for StateActionAnyMetadata {
    #[inline]
    fn default() -> Self {
        Self(u16::MAX.into())
    }
}

#[allow(unreachable_patterns)]
const _: () = {
    use ptr_meta::Pointee;
    use rkyv::rancor::{Fallible, Source};
    use rkyv::ser::{Allocator, Writer, WriterExt};
    use rkyv::traits::{ArchivePointee, LayoutRaw, NoUndef, Portable};
    use rkyv::{
        Archive, ArchiveUnsized, Archived, ArchivedMetadata, Deserialize, DeserializeUnsized, Serialize,
        SerializeUnsized,
    };
    use std::alloc::LayoutError;
    use std::ptr::DynMetadata;
    use std::{mem, ptr};

    use crate::logic::action::dodge::{ArchivedStateActionDodge, StateActionDodge};
    use crate::logic::action::dodge_npc::{ArchivedStateActionDodgeNpc, StateActionDodgeNpc};
    use crate::logic::action::empty::{ArchivedStateActionEmpty, StateActionEmpty};
    use crate::logic::action::general::{ArchivedStateActionGeneral, StateActionGeneral};
    use crate::logic::action::general_npc::{ArchivedStateActionGeneralNpc, StateActionGeneralNpc};
    use crate::logic::action::hit::{ArchivedStateActionHit, StateActionHit};
    use crate::logic::action::idle::{ArchivedStateActionIdle, StateActionIdle};
    use crate::logic::action::move_free::{ArchivedStateActionMoveFree, StateActionMoveFree};
    use crate::logic::action::move_free_npc::{ArchivedStateActionMoveFreeNpc, StateActionMoveFreeNpc};
    use crate::logic::action::move_toward_npc::{ArchivedStateActionMoveTowardNpc, StateActionMoveTowardNpc};
    use crate::utils::Castable;
    use ActionType::*;

    impl PartialEq for dyn StateActionAny {
        fn eq(&self, other: &Self) -> bool {
            match (self.typ(), other.typ()) {
                (Empty, Empty) => unsafe {
                    self.cast_unchecked::<StateActionEmpty>() == other.cast_unchecked::<StateActionEmpty>()
                },
                (Idle, Idle) => unsafe {
                    self.cast_unchecked::<StateActionIdle>() == other.cast_unchecked::<StateActionIdle>()
                },
                (MoveFree, MoveFree) => unsafe {
                    self.cast_unchecked::<StateActionMoveFree>() == other.cast_unchecked::<StateActionMoveFree>()
                },
                (MoveFreeNpc, MoveFreeNpc) => unsafe {
                    self.cast_unchecked::<StateActionMoveFreeNpc>() == other.cast_unchecked::<StateActionMoveFreeNpc>()
                },
                (MoveTowardNpc, MoveTowardNpc) => unsafe {
                    self.cast_unchecked::<StateActionMoveTowardNpc>()
                        == other.cast_unchecked::<StateActionMoveTowardNpc>()
                },
                (General, General) => unsafe {
                    self.cast_unchecked::<StateActionGeneral>() == other.cast_unchecked::<StateActionGeneral>()
                },
                (GeneralNpc, GeneralNpc) => unsafe {
                    self.cast_unchecked::<StateActionGeneralNpc>() == other.cast_unchecked::<StateActionGeneralNpc>()
                },
                (Dodge, Dodge) => unsafe {
                    self.cast_unchecked::<StateActionDodge>() == other.cast_unchecked::<StateActionDodge>()
                },
                (DodgeNpc, DodgeNpc) => unsafe {
                    self.cast_unchecked::<StateActionDodgeNpc>() == other.cast_unchecked::<StateActionDodgeNpc>()
                },
                (Hit, Hit) => unsafe {
                    self.cast_unchecked::<StateActionHit>() == other.cast_unchecked::<StateActionHit>()
                },
                _ => false,
            }
        }
    }

    impl LayoutRaw for dyn StateActionAny {
        fn layout_raw(metadata: DynMetadata<dyn StateActionAny>) -> Result<Layout, LayoutError> {
            unsafe {
                let null = ptr::from_raw_parts::<dyn StateActionAny>(ptr::null() as *const u8, metadata);
                Ok((*null).layout())
            }
        }
    }

    unsafe impl Pointee for dyn StateActionAny {
        type Metadata = DynMetadata<dyn StateActionAny>;
    }

    unsafe impl Pointee for dyn ArchivedStateActionAny {
        type Metadata = DynMetadata<dyn ArchivedStateActionAny>;
    }

    unsafe impl Portable for dyn ArchivedStateActionAny {}

    unsafe impl NoUndef for StateActionAnyMetadata {}

    impl ArchivePointee for dyn ArchivedStateActionAny {
        type ArchivedMetadata = StateActionAnyMetadata;

        fn pointer_metadata(archived: &Self::ArchivedMetadata) -> <Self as Pointee>::Metadata {
            let typ = ActionType::try_from(archived.0).expect("Invalid ActionType");
            let archived_ref: &Self = unsafe {
                match typ {
                    Empty => mem::transmute_copy::<usize, &ArchivedStateActionEmpty>(&0),
                    Idle => mem::transmute_copy::<usize, &ArchivedStateActionIdle>(&0),
                    MoveFree => mem::transmute_copy::<usize, &ArchivedStateActionMoveFree>(&0),
                    MoveFreeNpc => mem::transmute_copy::<usize, &ArchivedStateActionMoveFreeNpc>(&0),
                    MoveTowardNpc => mem::transmute_copy::<usize, &ArchivedStateActionMoveTowardNpc>(&0),
                    General => mem::transmute_copy::<usize, &ArchivedStateActionGeneral>(&0),
                    GeneralNpc => mem::transmute_copy::<usize, &ArchivedStateActionGeneralNpc>(&0),
                    Dodge => mem::transmute_copy::<usize, &ArchivedStateActionDodge>(&0),
                    DodgeNpc => mem::transmute_copy::<usize, &ArchivedStateActionDodgeNpc>(&0),
                    Hit => mem::transmute_copy::<usize, &ArchivedStateActionHit>(&0),
                    _ => unreachable!("pointer_metadata() Invalid ActionType"),
                }
            };
            ptr::metadata(archived_ref)
        }
    }

    impl ArchiveUnsized for dyn StateActionAny {
        type Archived = dyn ArchivedStateActionAny;

        fn archived_metadata(&self) -> ArchivedMetadata<Self> {
            StateActionAnyMetadata(self.typ().into())
        }
    }

    impl<S> SerializeUnsized<S> for dyn StateActionAny
    where
        S: Fallible + Allocator + Writer + ?Sized,
        S::Error: Source,
    {
        fn serialize_unsized(&self, serializer: &mut S) -> Result<usize, S::Error> {
            #[inline(always)]
            fn serialize<T, S>(
                state_any: &(dyn StateActionAny + 'static),
                serializer: &mut S,
            ) -> Result<usize, S::Error>
            where
                T: StateActionAny + Serialize<S> + 'static,
                S: Fallible + Allocator + Writer + ?Sized,
                S::Error: Source,
            {
                let state_ref = unsafe { state_any.cast_unchecked::<T>() };
                let resolver = state_ref.serialize(serializer)?;
                let res = serializer.align_for::<T>()?;
                unsafe { serializer.resolve_aligned(state_ref, resolver)? };
                Ok(res)
            }

            match self.typ() {
                Empty => serialize::<StateActionEmpty, _>(self, serializer),
                Idle => serialize::<StateActionIdle, _>(self, serializer),
                MoveFree => serialize::<StateActionMoveFree, _>(self, serializer),
                MoveFreeNpc => serialize::<StateActionMoveFreeNpc, _>(self, serializer),
                MoveTowardNpc => serialize::<StateActionMoveTowardNpc, _>(self, serializer),
                General => serialize::<StateActionGeneral, _>(self, serializer),
                GeneralNpc => serialize::<StateActionGeneralNpc, _>(self, serializer),
                Dodge => serialize::<StateActionDodge, _>(self, serializer),
                DodgeNpc => serialize::<StateActionDodgeNpc, _>(self, serializer),
                Hit => serialize::<StateActionHit, _>(self, serializer),
                _ => unreachable!("serialize_unsized() Invalid ActionType"),
            }
        }
    }

    impl<D> DeserializeUnsized<dyn StateActionAny, D> for dyn ArchivedStateActionAny
    where
        D: Fallible + ?Sized,
        D::Error: Source,
    {
        unsafe fn deserialize_unsized(
            &self,
            deserializer: &mut D,
            out: *mut dyn StateActionAny,
        ) -> Result<(), D::Error> {
            #[inline(always)]
            fn deserialize<T, D>(
                archived_any: &(dyn ArchivedStateActionAny + 'static),
                deserializer: &mut D,
                out: *mut dyn StateActionAny,
            ) -> Result<(), D::Error>
            where
                T: StateActionAny + Archive + 'static,
                D: Fallible + ?Sized,
                Archived<T>: Deserialize<T, D>,
            {
                let archived_ref: &Archived<T> = unsafe { archived_any.cast_unchecked() };
                let value: T = archived_ref.deserialize(deserializer)?;
                let ptr = out as *mut T;
                unsafe { ptr.write(value) };
                Ok(())
            }

            match self.typ() {
                Empty => deserialize::<StateActionEmpty, _>(self, deserializer, out),
                Idle => deserialize::<StateActionIdle, _>(self, deserializer, out),
                MoveFree => deserialize::<StateActionMoveFree, _>(self, deserializer, out),
                MoveFreeNpc => deserialize::<StateActionMoveFreeNpc, _>(self, deserializer, out),
                MoveTowardNpc => deserialize::<StateActionMoveTowardNpc, _>(self, deserializer, out),
                General => deserialize::<StateActionGeneral, _>(self, deserializer, out),
                GeneralNpc => deserialize::<StateActionGeneralNpc, _>(self, deserializer, out),
                Dodge => deserialize::<StateActionDodge, _>(self, deserializer, out),
                DodgeNpc => deserialize::<StateActionDodgeNpc, _>(self, deserializer, out),
                Hit => deserialize::<StateActionHit, _>(self, deserializer, out),
                _ => unreachable!("deserialize_unsized() Invalid ActionType"),
            }
        }

        fn deserialize_metadata(&self) -> DynMetadata<dyn StateActionAny> {
            let value_ref: &dyn StateActionAny = unsafe {
                match self.typ() {
                    Empty => mem::transmute_copy::<usize, &StateActionEmpty>(&0),
                    Idle => mem::transmute_copy::<usize, &StateActionIdle>(&0),
                    MoveFree => mem::transmute_copy::<usize, &StateActionMoveFree>(&0),
                    MoveFreeNpc => mem::transmute_copy::<usize, &StateActionMoveFreeNpc>(&0),
                    MoveTowardNpc => mem::transmute_copy::<usize, &StateActionMoveTowardNpc>(&0),
                    General => mem::transmute_copy::<usize, &StateActionGeneral>(&0),
                    GeneralNpc => mem::transmute_copy::<usize, &StateActionGeneralNpc>(&0),
                    Dodge => mem::transmute_copy::<usize, &StateActionDodge>(&0),
                    DodgeNpc => mem::transmute_copy::<usize, &StateActionDodgeNpc>(&0),
                    Hit => mem::transmute_copy::<usize, &StateActionHit>(&0),
                    _ => unreachable!("deserialize_metadata() Invalid ActionType"),
                }
            };
            ptr::metadata(value_ref)
        }
    }
};

macro_rules! impl_state_action {
    ($typ:ty, $state_enum:ident, $serde_tag:expr) => {
        paste::paste! {
            #[typetag::serde(name = $serde_tag)]
            unsafe impl $crate::logic::action::StateActionAny for $typ {
                #[inline]
                fn id(&self) -> u32 {
                    self._base.id
                }

                #[inline]
                fn typ(&self) -> $crate::utils::ActionType {
                    debug_assert_eq!(
                        self._base.typ,
                        $crate::utils::ActionType::$state_enum
                    );
                    $crate::utils::ActionType::$state_enum
                }

                #[inline]
                fn layout(&self) -> std::alloc::Layout {
                    std::alloc::Layout::new::<Self>()
                }
            }

            impl $crate::logic::action::ArchivedStateActionAny for [<Archived $typ>] {
                #[inline]
                fn id(&self) -> u32 {
                    self._base.id.to_native()
                }

                #[inline]
                fn typ(&self) -> $crate::utils::ActionType {
                    debug_assert_eq!(
                        self._base.typ,
                        $crate::utils::ActionType::$state_enum
                    );
                    $crate::utils::ActionType::$state_enum
                }
            }
        }
    };
}
pub(crate) use impl_state_action;

//
// LogicActionAny & LogicActionBase
//

pub unsafe trait LogicActionAny: Debug + Any {
    fn typ(&self) -> ActionType;
    fn save(&self) -> Box<dyn StateActionAny>;
    fn restore(&mut self, state: &(dyn StateActionAny + 'static)) -> XResult<()>;

    fn start(
        &mut self,
        ctx: &mut ContextUpdateEx,
        ctxa: &mut ContextAction,
        args: &ActionStartArgs,
    ) -> XResult<ActionStartReturn> {
        let (ptr, _) = (self as *mut Self).to_raw_parts();
        let base = unsafe { &mut *(ptr as *mut LogicActionBase) };
        base.start(ctx, ctxa, args)?;
        Ok(ActionStartReturn::new())
    }

    fn update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<ActionUpdateReturn>;

    fn fade_start(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<bool> {
        let (ptr, _) = (self as *mut Self).to_raw_parts();
        let base = unsafe { &mut *(ptr as *mut LogicActionBase) };
        base.fade_start(ctx, ctxa)?;
        Ok(false)
    }

    fn fade_update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<()> {
        let (ptr, _) = (self as *mut Self).to_raw_parts();
        let base = unsafe { &mut *(ptr as *mut LogicActionBase) };
        base.fade_update(ctx, ctxa)
    }

    fn stop(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<()> {
        let (ptr, _) = (self as *mut Self).to_raw_parts();
        let base = unsafe { &mut *(ptr as *mut LogicActionBase) };
        base.stop(ctx, ctxa)
    }

    fn finalize(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<()> {
        let (ptr, _) = (self as *mut Self).to_raw_parts();
        let base = unsafe { &mut *(ptr as *mut LogicActionBase) };
        base.finalize(ctx, ctxa)
    }
}

pub struct ContextAction<'a> {
    pub(crate) chara_id: NumID,
    pub(crate) inst_chara: Rc<InstCharacter>,
    pub(crate) chara_phy: &'a LogicCharaPhysics,
    pub(crate) ai_thinking: Option<&'a AiBrainThinking>,

    pub(crate) time_speed: f32,
    pub(crate) time_step: f32,
    pub(crate) frac_1_time_step: f32,
}

impl<'a> ContextAction<'a> {
    pub(crate) fn new(
        chara_id: NumID,
        inst_chara: Rc<InstCharacter>,
        chara_phy: &'a LogicCharaPhysics,
        ai_thinking: Option<&'a AiBrainThinking>,
    ) -> ContextAction<'a> {
        ContextAction {
            chara_id,
            inst_chara,
            chara_phy,
            ai_thinking,

            time_speed: 1.0,
            time_step: SPF,
            frac_1_time_step: 1.0 / SPF,
        }
    }

    pub(crate) fn set_time_normalized(&mut self, time_speed: f32) {
        if abs_diff_eq!(time_speed, 0.0, epsilon = 1e-4) {
            self.time_speed = 0.0;
            self.time_step = 0.0;
            self.frac_1_time_step = 0.0;
        }
        else {
            self.time_speed = time_speed;
            self.time_step = SPF * time_speed;
            self.frac_1_time_step = 1.0 / self.time_step;
        }
    }

    // pub(crate) fn set_player_inputs(&mut self, vars: &InputVariables, future_id: u64) -> XResult<()> {
    //     self.optimized_world_move = vars.optimized_world_move();
    //     self.view_dir_2d = vars.view_dir_2d;
    //     self.view_dir_3d = vars.view_dir_3d;
    //     // self.future_id = future_id;
    //     Ok(())
    // }
}

pub enum ActionInput {}

#[derive(Debug)]
pub struct ActionStartArgs<'t> {
    pub prev_action: Option<&'t dyn LogicActionAny>,

    /// The input key triggers this action.
    pub input_key: VirtualKey,

    /// The input direction triggers this action, in world space (not player space)).
    pub input_world_move_dir: Vec2xz,
}

impl<'t> ActionStartArgs<'t> {
    #[inline]
    pub fn new(
        prev_action: Option<&'t dyn LogicActionAny>,
        key: VirtualKey,
        world_move_dir: Vec2xz,
    ) -> ActionStartArgs<'t> {
        ActionStartArgs {
            prev_action,
            input_key: key,
            input_world_move_dir: world_move_dir,
        }
    }
}

#[derive(Debug, Default)]
pub struct ActionStartReturn {
    pub prev_fade_update: bool,
    pub clear_preinput: bool,
}

impl ActionStartReturn {
    #[inline]
    pub fn new() -> ActionStartReturn {
        ActionStartReturn::default()
    }
}

#[derive(Debug)]
pub struct ActionUpdateReturn {
    pub new_velocity: Vec3A,
    pub new_direction: Vec2xz,
    pub new_gravity: bool,
    pub clear_preinput: bool,
    pub derive_keeping: DeriveKeeping,

    // TODO: remove character attributes from action returns.
    pub poise_level: u16,
    pub dodge_active: bool,
}

// impl Default for ActionUpdateReturn {
//     #[inline]
//     fn default() -> Self {
//         Self {
//             new_velocity: Vec3A::ZERO,
//             new_direction: Vec2xz::ZERO,
//             new_gravity: true,
//             clear_preinput: false,
//             derive_keeping: DeriveKeeping::default(),
//         }
//     }
// }

impl ActionUpdateReturn {
    #[inline]
    pub fn new(direction: Vec2xz) -> ActionUpdateReturn {
        ActionUpdateReturn {
            new_velocity: Vec3A::ZERO,
            new_direction: direction,
            new_gravity: true,
            clear_preinput: false,
            derive_keeping: DeriveKeeping::default(),
            poise_level: 0,
            dodge_active: false,
        }
    }

    #[inline]
    pub fn set_velocity_2d(&mut self, velocity: Vec2xz) {
        self.new_velocity = velocity.as_vec3a();
    }

    #[inline]
    pub fn set_velocity(&mut self, velocity: Vec3A) {
        self.new_velocity = velocity.into();
    }

    #[inline]
    pub fn set_direction(&mut self, direction: Vec2xz) {
        self.new_direction = direction;
    }
}

#[repr(u8)]
#[csharp_enum]
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
pub enum LogicActionStatus {
    Starting,
    Running,
    Fading,
    Stopping,
    Finalized,
}

rkyv_self!(LogicActionStatus);

const LA_FLAG_DERIVE_SELF: u8 = 0x1;

#[derive(Debug)]
pub struct LogicActionBase {
    pub id: u32,
    pub inst: Rc<dyn InstActionAny>,
    pub status: LogicActionStatus,
    pub flags: u8,
    pub first_frame: u32,
    pub last_frame: u32,
    pub fade_in_weight: f32,
    pub keep_level: u16,
    pub poise_level: u16,
}

interface!(LogicActionAny, LogicActionBase);

impl LogicActionBase {
    pub fn new(id: u32, inst: Rc<dyn InstActionAny>) -> LogicActionBase {
        LogicActionBase {
            id,
            inst,
            status: LogicActionStatus::Starting,
            flags: 0,
            first_frame: 0,
            last_frame: u32::MAX,
            fade_in_weight: 0.0,
            keep_level: 0,
            poise_level: 0,
        }
    }

    #[inline(always)]
    pub fn set_derive_self(&mut self, enabled: bool) {
        if enabled {
            self.flags |= LA_FLAG_DERIVE_SELF;
        }
        else {
            self.flags &= !LA_FLAG_DERIVE_SELF;
        }
    }

    #[inline(always)]
    pub fn derive_self(&self) -> bool {
        self.flags & LA_FLAG_DERIVE_SELF != 0
    }

    pub fn reuse(&mut self, id: u32) -> XResult<()> {
        *self = LogicActionBase::new(id, self.inst.clone());
        Ok(())
    }

    pub fn save(&self, typ: ActionType) -> StateActionBase {
        StateActionBase {
            id: self.id,
            tmpl_id: self.inst.tmpl_id,
            typ,
            status: self.status,
            flags: 0,
            first_frame: self.first_frame,
            last_frame: self.last_frame,
            fade_in_weight: self.fade_in_weight,
            fade_joint_weights_index: EMPTY_JOINT_WEIGHT_INDEX,
            keep_level: self.keep_level,
            animations: Default::default(),
        }
    }

    pub fn restore(&mut self, state: &StateActionBase) {
        self.status = state.status;
        self.first_frame = state.first_frame;
        self.last_frame = state.last_frame;
        self.fade_in_weight = state.fade_in_weight;
        self.keep_level = state.keep_level;
    }

    pub fn start(&mut self, ctx: &ContextUpdateEx, _ctxa: &mut ContextAction, args: &ActionStartArgs) -> XResult<()> {
        if unlikely(self.status != LogicActionStatus::Starting) {
            return xres!(Unexpected; "status != Starting");
        }
        log::info!("LogicActionAny::start() id={} tmpl={}", self.id, self.inst.tmpl_id);
        self.status = LogicActionStatus::Running;
        self.first_frame = ctx.time.frame;
        if args.prev_action.is_none() {
            self.fade_in_weight = 1.0;
        }
        Ok(())
    }

    pub fn update(&mut self, _ctx: &ContextUpdateEx, _ctxa: &mut ContextAction) -> XResult<()> {
        if unlikely(self.status != LogicActionStatus::Running) {
            return xres!(Unexpected; "status != Running");
        }
        Ok(())
    }

    pub fn fade_start(&mut self, _ctx: &ContextUpdateEx, _ctxa: &mut ContextAction) -> XResult<()> {
        if unlikely(self.status != LogicActionStatus::Running) {
            return xres!(Unexpected; "status != Running");
        }
        log::info!("LogicActionAny::fade_start() id={} tmpl={}", self.id, self.inst.tmpl_id);
        self.status = LogicActionStatus::Fading;
        Ok(())
    }

    pub fn fade_update(&mut self, _ctx: &ContextUpdateEx, _ctxa: &mut ContextAction) -> XResult<()> {
        if unlikely(self.status != LogicActionStatus::Fading) {
            return xres!(Unexpected; "status != Fading");
        }
        Ok(())
    }

    pub fn stop(&mut self, _ctx: &ContextUpdateEx, _ctxa: &mut ContextAction) -> XResult<()> {
        if unlikely(matches!(
            self.status,
            LogicActionStatus::Stopping | LogicActionStatus::Finalized
        )) {
            return xres!(Unexpected; "status != Starting/Running/Fading");
        }
        log::info!("LogicActionAny::stop() id={} tmpl={}", self.id, self.inst.tmpl_id);
        self.status = LogicActionStatus::Stopping;
        Ok(())
    }

    pub fn finalize(&mut self, ctx: &ContextUpdateEx, _ctxa: &mut ContextAction) -> XResult<()> {
        if unlikely(self.status != LogicActionStatus::Stopping) {
            return xres!(Unexpected; "status != Stopping");
        }
        log::info!("LogicActionAny::finalize() id={} tmpl={}", self.id, self.inst.tmpl_id);
        self.status = LogicActionStatus::Finalized;
        self.last_frame = ctx.time.frame;
        Ok(())
    }

    #[inline]
    pub fn tmpl_id(&self) -> TmplID {
        self.inst.tmpl_id
    }

    #[inline]
    pub fn is_starting(&self) -> bool {
        self.status.is_starting()
    }

    #[inline]
    pub fn is_running(&self) -> bool {
        self.status.is_running()
    }

    #[inline]
    pub fn is_stopping(&self) -> bool {
        self.status.is_stopping()
    }

    #[inline]
    pub fn is_fading(&self) -> bool {
        self.status.is_fading()
    }

    #[inline]
    pub fn is_finalized(&self) -> bool {
        self.status.is_finalized()
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        self.status.is_active()
    }

    #[inline]
    pub fn is_inactive(&self) -> bool {
        self.status.is_inactive()
    }
}

//
// Others
//

impl LogicActionStatus {
    #[inline]
    pub fn is_starting(&self) -> bool {
        *self == LogicActionStatus::Starting
    }

    #[inline]
    pub fn is_running(&self) -> bool {
        *self == LogicActionStatus::Running
    }

    #[inline]
    pub fn is_stopping(&self) -> bool {
        *self == LogicActionStatus::Stopping
    }

    #[inline]
    pub fn is_fading(&self) -> bool {
        *self == LogicActionStatus::Fading
    }

    #[inline]
    pub fn is_finalized(&self) -> bool {
        *self == LogicActionStatus::Finalized
    }

    #[inline]
    pub fn is_active(&self) -> bool {
        matches!(self, LogicActionStatus::Starting | LogicActionStatus::Running)
    }

    #[inline]
    pub fn is_inactive(&self) -> bool {
        matches!(
            self,
            LogicActionStatus::Stopping | LogicActionStatus::Fading | LogicActionStatus::Finalized
        )
    }
}

#[repr(C)]
#[csharp_out(Value)]
#[derive(Debug, Default, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct DeriveKeeping {
    pub action_id: TmplID,
    pub keep_level: u16,
    pub end_time: f32,
}

impl DeriveKeeping {
    #[inline]
    pub fn is_valid(&self) -> bool {
        self.action_id.is_valid()
    }

    #[inline]
    pub fn is_invalid(&self) -> bool {
        self.action_id.is_invalid()
    }

    #[inline]
    pub fn clear(&mut self) {
        *self = Self::default();
    }
}

rkyv_self!(DeriveKeeping);

#[cfg(test)]
mod tests {
    use super::*;
    use crate::utils::sb;

    #[test]
    fn test_state_action_animation_flags() {
        let anim = StateActionAnimation::new(sb!("run.ozz"), 1, 0.5, 0.5);
        assert!(!anim.weapon_control());
        assert!(!anim.hit_motion());
        assert!(!anim.shape_key());
        assert!(!anim.additive_blending());
        assert!(!anim.skip_fade_in());

        let mut anim = StateActionAnimation::new(sb!("run.ozz"), 1, 0.5, 0.5);
        anim.set_weapon_control(true)
            .set_hit_motion(true)
            .set_shape_key(true)
            .set_additive_blending(true)
            .set_skip_fade_in(true);
        assert!(anim.weapon_control());
        assert!(anim.hit_motion());
        assert!(anim.shape_key());
        assert!(anim.additive_blending());
        assert!(anim.skip_fade_in());
    }
}
