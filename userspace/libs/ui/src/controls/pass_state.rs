use egui::{Context, Id};

pub(super) fn keep<T: 'static + Clone + Send + Sync>(ctx: &Context, id: Id, state: T) {
    let pass = ctx.cumulative_pass_nr();
    ctx.data_mut(|data| data.insert_temp(id, Some((pass, state))));
}

// The program can hide a control for some time. When the control comes back, the user sees a
// new control: its list or its menu is closed, and it shows no error. So we drop a state that
// is older than one pass.
pub(super) fn take_from_last_pass<T>(ctx: &Context, id: Id) -> Option<T>
where
    T: 'static + Clone + Send + Sync,
{
    let kept: Option<Option<(u64, T)>> = ctx.data_mut(|data| data.remove_temp(id));
    let (pass, state) = kept.flatten()?;
    (pass + 1 == ctx.cumulative_pass_nr()).then_some(state)
}
