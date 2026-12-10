//! How a part of the window hands an action to the window without knowing the window: the
//! sidebar's rows and buttons, and later the overlays, call the sink from their listeners.

use std::rc::Rc;

use browser_core::state::Action;
use gpui::{App, Window};

pub type ActionSink = Rc<dyn Fn(&Action, &mut Window, &mut App)>;
