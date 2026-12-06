use gpui_kit::{
    AnyElement, App, Context, IntoElement, ParentElement as _, PathPromptOptions, SharedString, Styled as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, StyledExt as _,
        button::{Button, ButtonVariants as _},
        h_flex, v_flex,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    parts::{Heading, boxed, page, row},
    settings_tab::SettingsTab,
};
use crate::{
    app::agent::{agent_standing, check_agent, sign_in},
    ask::{AgentChoices, Model, Standing},
    ui::Look as _,
};

const AGENT: &str = "Agent";
const AGENT_ABOUT: &str = "Ask the agent, in the menu of a comparison's lines, has an agent explain code, say why it was written that way or propose other ways. \
     The answer comes from a copy of the session that wrote the lines when SterneGit finds it. The menu shows once the program below is found and signed in.";
const PROGRAM: &str = "Program";
const PROGRAM_ABOUT: &str = "The claude program that answers. SterneGit looks for it on the PATH, then where the Claude desktop app keeps its own.";
const FOUND: &str = "Found";
const CHOSEN: &str = "Chosen";
const NOT_FOUND: &str = "Not found on this computer";
const CHOSEN_MISSING: &str = "The chosen program is gone";
const LOOKING: &str = "Looking…";
const CHOOSE: &str = "Choose…";
const FIND_IT: &str = "Find it for me";
const CHOOSE_PROMPT: &str = "Use this program";
const ACCOUNT: &str = "Claude account";
const ACCOUNT_ABOUT: &str = "Questions are asked with your Claude account and count on its plan. Sign in opens a terminal that runs claude auth login: \
     finish in the browser page it opens. SterneGit never sees your password.";
const SIGNED_IN: &str = "Signed in";
const SIGNED_OUT: &str = "Not signed in";
const NO_PROGRAM: &str = "Needs the program above";
const SIGN_IN: &str = "Sign in";
const CHECK_AGAIN: &str = "Check again";
const MODEL: &str = "Model";
const MODEL_ABOUT: &str = "Sonnet is light and explains code well; Opus and Fable weigh more on your plan. \
     Rereading a long session costs the most, whatever the model.";
const PICKER_RADIUS: f32 = 8.;

fn model_label(model: Model) -> &'static str {
    match model {
        Model::Sonnet => "Sonnet",
        Model::Opus => "Opus",
        Model::Haiku => "Haiku",
        Model::Fable => "Fable",
    }
}

impl SettingsTab {
    fn save_agent(&mut self, choices: AgentChoices, cx: &mut Context<Self>) {
        choices.save();
        self.agent = Some(choices);
        check_agent(cx);
        cx.notify();
    }

    fn choose_agent_program(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let paths = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(CHOOSE_PROMPT.into()),
        });
        cx.spawn_in(window, async move |this, cx| {
            let Ok(Ok(Some(paths))) = paths.await else {
                return;
            };
            let Some(chosen) = paths.into_iter().next() else {
                return;
            };
            let _ = this.update(cx, |this, cx| {
                let choices = AgentChoices {
                    program: Some(chosen.display().to_string()),
                    ..AgentChoices::saved()
                };
                this.save_agent(choices, cx);
            });
        })
        .detach();
    }

    pub(super) fn agent_page(&mut self, cx: &mut Context<Self>) -> AnyElement {
        let choices = self.agent.get_or_insert_with(AgentChoices::saved).clone();
        let standing = agent_standing(cx);
        let chosen = choices.program.is_some();
        let (muted, red, green, mono) = (
            cx.theme().muted_foreground,
            cx.theme().red,
            cx.theme().green,
            cx.theme().mono_font_family.clone(),
        );
        let found = match (&standing, chosen) {
            (None, _) => (LOOKING.to_owned(), muted),
            (Some(Standing::SignedOut(program) | Standing::Ready(program)), true) => (format!("{CHOSEN}: {}", program.display()), muted),
            (Some(Standing::SignedOut(program) | Standing::Ready(program)), false) => (format!("{FOUND}: {}", program.display()), muted),
            (Some(Standing::Missing), true) => (CHOSEN_MISSING.to_owned(), red),
            (Some(Standing::Missing), false) => (NOT_FOUND.to_owned(), red),
        };
        let program_row = row()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().sm_text().font_medium().child(PROGRAM))
                    .child(div().xs_text().text_color(muted).child(PROGRAM_ABOUT))
                    .child(div().xs_text().font_family(mono).text_color(found.1).child(SharedString::from(found.0))),
            )
            .when(chosen, |this| {
                this.child(Button::new("find-agent-program").ghost().small().label(FIND_IT).on_click(cx.listener(|this, _, _, cx| {
                    let choices = AgentChoices {
                        program: None,
                        ..AgentChoices::saved()
                    };
                    this.save_agent(choices, cx);
                })))
            })
            .child(
                Button::new("choose-agent-program")
                    .small()
                    .label(CHOOSE)
                    .on_click(cx.listener(|this, _, window, cx| this.choose_agent_program(window, cx))),
            )
            .into_any_element();
        let signed = match &standing {
            None => (LOOKING, muted),
            Some(Standing::Missing) => (NO_PROGRAM, muted),
            Some(Standing::SignedOut(_)) => (SIGNED_OUT, red),
            Some(Standing::Ready(_)) => (SIGNED_IN, green),
        };
        let signed_out = matches!(standing, Some(Standing::SignedOut(_)));
        let account_row = row()
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .gap_0p5()
                    .child(div().sm_text().font_medium().child(ACCOUNT))
                    .child(div().xs_text().text_color(muted).child(ACCOUNT_ABOUT))
                    .child(div().xs_text().font_medium().text_color(signed.1).child(signed.0)),
            )
            .child(
                Button::new("check-agent-again")
                    .ghost()
                    .small()
                    .label(CHECK_AGAIN)
                    .on_click(|_, _, cx| check_agent(cx)),
            )
            .when(!matches!(standing, Some(Standing::Ready(_))), |this| {
                this.child(
                    Button::new("sign-in-to-agent")
                        .primary()
                        .small()
                        .label(SIGN_IN)
                        .disabled(!signed_out)
                        .on_click(|_, _, cx| sign_in(cx)),
                )
            })
            .into_any_element();
        let picked = cx.theme().list_active;
        let current = choices.model;
        let models = h_flex()
            .flex_none()
            .gap_0p5()
            .p_0p5()
            .border_1()
            .border_color(cx.theme().border)
            .rounded(px(PICKER_RADIUS))
            .children(Model::ALL.into_iter().map(|model| {
                Button::new(SharedString::from(format!("agent-model-{}", model.alias())))
                    .ghost()
                    .small()
                    .label(model_label(model))
                    .selected(model == current)
                    .when(model == current, |button| button.bg(picked))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        let choices = AgentChoices {
                            model,
                            ..AgentChoices::saved()
                        };
                        this.save_agent(choices, cx);
                    }))
            }));
        let model_row = setting(MODEL, MODEL_ABOUT, cx).child(models).into_any_element();
        page(
            v_flex()
                .gap_6()
                .child(Heading::new(AGENT).about(AGENT_ABOUT).render(cx))
                .child(boxed(vec![program_row, account_row, model_row], cx)),
        )
        .into_any_element()
    }
}

fn setting(title: &'static str, about: &'static str, cx: &App) -> gpui_kit::Div {
    row().child(
        v_flex()
            .flex_1()
            .min_w_0()
            .gap_0p5()
            .child(div().sm_text().font_medium().child(title))
            .child(div().xs_text().text_color(cx.theme().muted_foreground).child(about)),
    )
}
