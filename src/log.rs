//! Where messages go: the console, or the GUI's log when it sets a sink.

use std::sync::{Arc, Mutex};

type Sink = Arc<dyn Fn(&str) + Send + Sync>;
static SINK: Mutex<Option<Sink>> = Mutex::new(None);

pub fn set_sink(f: impl Fn(&str) + Send + Sync + 'static) {
    *SINK.lock().unwrap() = Some(Arc::new(f));
}

pub fn say(s: &str) {
    let sink = SINK.lock().unwrap().clone();
    match sink {
        Some(f) => f(s),
        None => println!("{s}"),
    }
}

#[macro_export]
macro_rules! say {
    ($($t:tt)*) => { $crate::log::say(&format!($($t)*)) };
}
