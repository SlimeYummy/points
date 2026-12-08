mod base;
mod dodge;
mod dodge_npc;
mod empty;
mod general;
mod general_npc;
mod hit;
mod idle;
mod move_free;
mod move_free_npc;
mod move_toward_npc;
mod root_motion;
#[cfg(test)]
mod test_utils;

pub use base::*;
pub use dodge::*;
pub use dodge_npc::*;
pub use empty::*;
pub use general::*;
pub use general_npc::*;
pub use hit::*;
pub use idle::*;
pub use move_free::*;
pub use move_free_npc::*;
pub use move_toward_npc::*;
pub use root_motion::*;

use std::rc::Rc;

use crate::animation::JointWeightsTable;
use crate::instance::InstActionAny;
use crate::logic::game::ContextUpdateEx;
use crate::utils::{ActionType, Castable, XResult, xres};

pub(crate) fn new_logic_action(
    ctx: &mut ContextUpdateEx,
    inst_act: Rc<dyn InstActionAny + 'static>,
    joint_weights_table: Option<Rc<JointWeightsTable>>,
) -> XResult<Box<dyn LogicActionAny + 'static>> {
    use ActionType::*;

    let logic_act: Box<dyn LogicActionAny> = match inst_act.typ() {
        Empty => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionEmpty::new(ctx, inst_act, joint_weights_table))
        }
        Idle => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionIdle::new(ctx, inst_act, joint_weights_table)?)
        }
        MoveFree => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionMoveFree::new(ctx, inst_act, joint_weights_table)?)
        }
        MoveFreeNpc => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionMoveFreeNpc::new(ctx, inst_act, joint_weights_table)?)
        }
        MoveTowardNpc => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionMoveTowardNpc::new(ctx, inst_act, joint_weights_table)?)
        }
        General => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionGeneral::new(ctx, inst_act, joint_weights_table)?)
        }
        GeneralNpc => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionGeneralNpc::new(ctx, inst_act, joint_weights_table)?)
        }
        Dodge => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionDodge::new(ctx, inst_act, joint_weights_table)?)
        }
        DodgeNpc => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionDodgeNpc::new(ctx, inst_act, joint_weights_table)?)
        }
        Hit => {
            let inst_act = unsafe { inst_act.cast_unchecked() };
            Box::new(LogicActionHit::new(ctx, inst_act, joint_weights_table)?)
        }
        _ => return xres!(BadType),
    };
    Ok(logic_act)
}

pub(crate) fn try_reuse_logic_action(
    logic_act: &mut Box<dyn LogicActionAny>,
    ctx: &mut ContextUpdateEx,
    inst_act: Rc<dyn InstActionAny>,
    joint_weights_table: Option<Rc<JointWeightsTable>>,
) -> XResult<bool> {
    use ActionType::*;

    match inst_act.typ() {
        Empty => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionEmpty>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionEmpty::new(ctx, inst_act, joint_weights_table);
                return Ok(true);
            }
        }
        Idle => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionIdle>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionIdle::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        MoveFree => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionMoveFree>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionMoveFree::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        MoveFreeNpc => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionMoveFreeNpc>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionMoveFreeNpc::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        MoveTowardNpc => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionMoveTowardNpc>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionMoveTowardNpc::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        General => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionGeneral>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionGeneral::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        GeneralNpc => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionGeneralNpc>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionGeneralNpc::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        Dodge => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionDodge>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionDodge::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        DodgeNpc => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionDodgeNpc>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionDodgeNpc::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        Hit => {
            if let Ok(logic_act) = logic_act.cast::<LogicActionHit>() {
                let inst_act = unsafe { inst_act.cast_unchecked() };
                *logic_act = LogicActionHit::new(ctx, inst_act, joint_weights_table)?;
                return Ok(true);
            }
        }
        _ => return Ok(false),
    }
    Ok(false)
}
