use crate::animation::JointWeightsTable;
use critical_point_macros::csharp_out;
use glam_ext::Vec2xz;
use std::fmt::Debug;
use std::rc::Rc;

use crate::instance::InstActionEmpty;
use crate::logic::action::base::{
    ActionUpdateReturn, ContextAction, LogicActionAny, LogicActionBase, StateActionAny, StateActionBase,
    impl_state_action,
};
use crate::logic::game::ContextUpdateEx;
use crate::utils::{ActionType, XResult, extend};

#[repr(C)]
#[csharp_out(Ref)]
#[derive(Debug, PartialEq, serde::Serialize, serde::Deserialize, rkyv::Archive, rkyv::Serialize, rkyv::Deserialize)]
#[rkyv(derive(Debug))]
pub struct StateActionEmpty {
    pub _base: StateActionBase,
}

extend!(StateActionEmpty, StateActionBase);

impl Default for StateActionEmpty {
    fn default() -> Self {
        StateActionEmpty {
            _base: StateActionBase::new(ActionType::Empty),
        }
    }
}

impl_state_action!(StateActionEmpty, Empty, "Empty");

#[repr(C)]
#[derive(Debug)]
pub struct LogicActionEmpty {
    _base: LogicActionBase,
}

extend!(LogicActionEmpty, LogicActionBase);

impl LogicActionEmpty {
    pub fn new(
        ctx: &mut ContextUpdateEx,
        inst: Rc<InstActionEmpty>,
        _jwt: Option<Rc<JointWeightsTable>>,
    ) -> LogicActionEmpty {
        LogicActionEmpty {
            _base: LogicActionBase::new(ctx.identity.gen_action_id(), inst),
        }
    }

    pub fn new_with_id(id: u32, inst: Rc<InstActionEmpty>) -> LogicActionEmpty {
        LogicActionEmpty {
            _base: LogicActionBase::new(id, inst),
        }
    }
}

unsafe impl LogicActionAny for LogicActionEmpty {
    fn typ(&self) -> ActionType {
        ActionType::Empty
    }

    fn save(&self) -> Box<dyn StateActionAny> {
        Box::new(StateActionEmpty {
            _base: self._base.save(self.typ()),
        })
    }

    fn restore(&mut self, _state: &(dyn StateActionAny + 'static)) -> XResult<()> {
        self._base.restore(_state);
        Ok(())
    }

    fn update(&mut self, ctx: &mut ContextUpdateEx, ctxa: &mut ContextAction) -> XResult<ActionUpdateReturn> {
        self._base.update(ctx, ctxa)?;
        Ok(ActionUpdateReturn::new(Vec2xz::ZERO))
    }
}
