use std::time::Duration;

use gpui_kit::{App, AppContext as _, BorrowAppContext as _, Global, Task};

use crate::ask::{self, AgentChoices, Standing};

const LOOKS_AGAIN_EVERY: Duration = Duration::from_secs(2);
const LOOKS_AFTER_SIGN_IN: usize = 150;

#[derive(Default)]
pub(crate) struct Agent {
    standing: Option<Standing>,
    check: Option<Task<()>>,
    watch: Option<Task<()>>,
}

impl Global for Agent {}

pub(crate) fn install_agent(cx: &mut App) {
    cx.set_global(Agent::default());
    check_agent(cx);
}

pub(crate) fn agent_standing(cx: &App) -> Option<Standing> {
    cx.try_global::<Agent>().and_then(|agent| agent.standing.clone())
}

pub(crate) fn agent_is_ready(cx: &App) -> bool {
    matches!(agent_standing(cx), Some(Standing::Ready(_)))
}

fn took(standing: Standing, cx: &mut App) {
    if agent_standing(cx).as_ref() != Some(&standing) {
        cx.update_global::<Agent, _>(|agent, _| agent.standing = Some(standing));
    }
}

pub(crate) fn check_agent(cx: &mut App) {
    let check = cx.spawn(async move |cx| {
        let standing = cx
            .background_spawn(async { ask::standing(AgentChoices::saved().program.as_deref()) })
            .await;
        let _ = cx.update(|cx| took(standing, cx));
    });
    cx.update_global::<Agent, _>(|agent, _| agent.check = Some(check));
}

pub(crate) fn sign_in(cx: &mut App) {
    let Some(Standing::SignedOut(program)) = agent_standing(cx) else {
        return;
    };
    if ask::open_sign_in(&program).is_err() {
        return;
    }
    let watch = cx.spawn(async move |cx| {
        for _ in 0..LOOKS_AFTER_SIGN_IN {
            cx.background_executor().timer(LOOKS_AGAIN_EVERY).await;
            let standing = cx
                .background_spawn(async { ask::standing(AgentChoices::saved().program.as_deref()) })
                .await;
            let ready = matches!(standing, Standing::Ready(_));
            let _ = cx.update(|cx| took(standing, cx));
            if ready {
                break;
            }
        }
    });
    cx.update_global::<Agent, _>(|agent, _| agent.watch = Some(watch));
}
