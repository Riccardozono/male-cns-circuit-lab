use rquickjs::{Ctx, Function, Result};
use std::{cell::Cell, rc::Rc};

pub use circuit_core::random::Random;
pub fn create(ctx: Ctx<'_>, seed: f64) -> Result<Function<'_>> {
    let state = Rc::new(Cell::new(seed));
    let cursor = state.clone();
    let draw = Function::new(ctx.clone(), move || {
        let mut random = Random::new(cursor.get());
        let value = random.draw();
        cursor.set(random.state());
        value
    })?;
    draw.set("getState", Function::new(ctx, move || state.get())?)?;
    Ok(draw)
}
