use sternegit_protocol::SshKey;
use gpui_kit::{
    AnyElement, App, Context, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, Render, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window,
    assets::IconName,
    component::{ActiveTheme as _, Icon, Sizable as _, h_flex, v_flex},
    div,
    px,
};

use super::{failure::Trouble, interface_page::zoom_label, updates_page::ready_version};
use crate::{
    accounts::AccountId,
    ask::AgentChoices,
    app::{
        agent::{Agent, check_agent},
        connectors::{Connectors, mark_seen, note_failure},
        readers::{Readers, mark_seen as mark_reader_seen},
        updates::Updates,
        zoom::{Zoom, current_zoom},
    },
    connect::Standing,
    net::services::ConnectorId,
    read::ReaderId,
    ui::{Look as _, SectionHeader, list_row, run_async_in_background},
};

const NAV_WIDTH: f32 = 224.;
const SETTINGS: &str = "Settings";
const ACCOUNTS: &str = "Accounts";
const CONNECTORS: &str = "Connectors";
const READERS: &str = "Readers";
const INTERFACE: &str = "Interface";
const AGENT: &str = "Agent";
const UPDATES: &str = "Updates";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Page {
    Accounts,
    Account(AccountId),
    Connectors,
    Connector(ConnectorId),
    Readers,
    Reader(ReaderId),
    Interface,
    Agent,
    Updates,
}

pub(crate) enum ServerKeys {
    Reading(#[expect(dead_code)] Task<()>),
    Read(Vec<SshKey>),
    Failed(Trouble),
}

pub(crate) struct SettingsTab {
    pub(super) page: Page,
    pub(super) server_keys: Option<(AccountId, ServerKeys)>,
    pub(super) note: Option<SharedString>,
    pub(super) agent: Option<AgentChoices>,
    focus: FocusHandle,
    _connectors: Subscription,
    _readers: Subscription,
    _updates: Subscription,
    _agent: Subscription,
}

impl SettingsTab {
    pub(crate) fn new(page: Page, cx: &mut Context<Self>) -> Self {
        let connectors = cx.observe_global::<Connectors>(|this, cx| {
            this.settle_page(cx);
            cx.notify();
        });
        let readers = cx.observe_global::<Readers>(|this, cx| {
            this.settle_page(cx);
            cx.notify();
        });
        let updates = cx.observe_global::<Updates>(|_, cx| cx.notify());
        let mut this = Self {
            page: Page::Accounts,
            server_keys: None,
            note: None,
            agent: None,
            focus: cx.focus_handle(),
            _connectors: connectors,
            _readers: readers,
            _updates: updates,
            _agent: cx.observe_global::<Agent>(|_, cx| cx.notify()),
        };
        this.show(page, cx);
        this
    }

    pub(crate) fn show(&mut self, page: Page, cx: &mut Context<Self>) {
        self.note = None;
        if page == Page::Agent {
            check_agent(cx);
        }
        if let Page::Connector(id) = &page {
            let updated = Connectors::of(cx)
                .connector(id)
                .is_some_and(|connector| connector.standing == Standing::Updated);
            if updated {
                mark_seen(cx, id);
            }
        }
        if let Page::Reader(id) = &page {
            let updated = Readers::of(cx)
                .reader(id)
                .is_some_and(|reader| reader.standing == crate::plugin::Standing::Updated);
            if updated {
                mark_reader_seen(cx, id);
            }
        }
        if let Page::Account(id) = &page {
            self.read_server_keys(id.clone(), cx);
        }
        self.page = page;
        cx.notify();
    }

    pub(super) fn tell(&mut self, note: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.note = Some(note.into());
        cx.notify();
    }

    pub(super) fn read_server_keys(&mut self, id: AccountId, cx: &mut Context<Self>) {
        let connectors = Connectors::of(cx);
        let Some(forge) = connectors.forge(&id, None) else {
            self.server_keys = None;
            return;
        };
        let offers_keys = connectors
            .account(&id)
            .and_then(|account| connectors.service_of(&account))
            .is_some_and(|choice| choice.manifest.features.iter().any(|feature| feature == "ssh_keys"));
        if !offers_keys {
            self.server_keys = None;
            return;
        }
        let account = id.clone();
        let task = run_async_in_background(cx, forge.ssh_keys(), move |this, result, cx| {
            if let Err(error) = &result {
                note_failure(cx, &account, error);
            }
            let read = match result {
                Ok(keys) => ServerKeys::Read(keys),
                Err(error) => ServerKeys::Failed(Trouble::of(&error, &account, cx)),
            };
            if this.server_keys.as_ref().is_some_and(|(shown, _)| *shown == account) {
                this.server_keys = Some((account, read));
                cx.notify();
            }
        });
        self.server_keys = Some((id, ServerKeys::Reading(task)));
    }

    fn settle_page(&mut self, cx: &mut Context<Self>) {
        let connectors = Connectors::of(cx);
        let gone = match &self.page {
            Page::Account(id) => connectors.is_ready() && connectors.account(id).is_none(),
            Page::Connector(id) => connectors.is_ready() && connectors.connector(id).is_none(),
            Page::Reader(id) => Readers::of(cx).is_ready() && Readers::of(cx).reader(id).is_none(),
            Page::Accounts | Page::Connectors | Page::Readers | Page::Interface | Page::Agent | Page::Updates => false,
        };
        if gone {
            self.page = match self.page {
                Page::Account(_) => Page::Accounts,
                Page::Reader(_) => Page::Readers,
                _ => Page::Connectors,
            };
        }
    }

    fn nav(&self, cx: &mut Context<Self>) -> impl IntoElement {
        let connectors = Connectors::of(cx);
        let accounts = connectors.accounts().len();
        let waiting = connectors.waiting().count();
        let on_accounts = matches!(self.page, Page::Accounts | Page::Account(_));
        let on_connectors = matches!(self.page, Page::Connectors | Page::Connector(_));
        let on_readers = matches!(self.page, Page::Readers | Page::Reader(_));
        let readers_waiting = Readers::of(cx).waiting();
        let zoom = current_zoom(cx);
        let theme = cx.theme();
        let (muted, yellow, green, sidebar, border) =
            (theme.muted_foreground, theme.yellow, theme.green, theme.sidebar, theme.border);
        let nav_row = |id: &'static str, icon: IconName, label: &'static str, selected: bool, trailing: AnyElement| {
            list_row(id, selected).px_3().child(
                h_flex()
                    .w_full()
                    .gap_2()
                    .child(Icon::new(icon).small().text_color(muted))
                    .child(div().flex_1().sm_text().child(label))
                    .child(trailing),
            )
        };
        let count = div().xs_text().text_color(muted).child(accounts.to_string()).into_any_element();
        let zoomed = match zoom == Zoom::ACTUAL_SIZE {
            true => div().into_any_element(),
            false => div().xs_text().text_color(muted).child(zoom_label(zoom)).into_any_element(),
        };
        let ready = match ready_version(cx) {
            Some(version) => div().xs_text().text_color(green).child(version).into_any_element(),
            None => div().into_any_element(),
        };
        let badge_of = |waiting: usize| match waiting {
            0 => div().into_any_element(),
            waiting => div()
                .min_w(px(18.))
                .h(px(18.))
                .px(px(5.))
                .rounded(px(9.))
                .bg(yellow)
                .text_color(gpui_kit::black())
                .text_size(px(11.))
                .line_height(px(18.))
                .font_weight(gpui_kit::FontWeight::SEMIBOLD)
                .text_center()
                .child(waiting.to_string())
                .into_any_element(),
        };
        v_flex()
            .flex_none()
            .w(px(NAV_WIDTH))
            .h_full()
            .bg(sidebar)
            .border_r_1()
            .border_color(border)
            .child(SectionHeader::new(SETTINGS))
            .child(
                nav_row("settings-accounts", IconName::User, ACCOUNTS, on_accounts, count)
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Accounts, cx))),
            )
            .child(
                nav_row("settings-connectors", IconName::Plug, CONNECTORS, on_connectors, badge_of(waiting))
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Connectors, cx))),
            )
            .child(
                nav_row("settings-readers", IconName::FileCode, READERS, on_readers, badge_of(readers_waiting))
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Readers, cx))),
            )
            .child(
                nav_row("settings-interface", IconName::Monitor, INTERFACE, self.page == Page::Interface, zoomed)
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Interface, cx))),
            )
            .child(
                nav_row("settings-agent", IconName::MessageCircleQuestionMark, AGENT, self.page == Page::Agent, div().into_any_element())
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Agent, cx))),
            )
            .child(
                nav_row("settings-updates", IconName::Download, UPDATES, self.page == Page::Updates, ready)
                    .on_click(cx.listener(|this, _, _, cx| this.show(Page::Updates, cx))),
            )
    }
}

impl Focusable for SettingsTab {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for SettingsTab {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let content = match self.page.clone() {
            Page::Accounts => self.accounts_page(window, cx),
            Page::Account(id) => self.account_page(&id, window, cx),
            Page::Connectors => self.connectors_page(cx),
            Page::Connector(id) => self.connector_page(&id, cx),
            Page::Readers => self.readers_page(cx),
            Page::Reader(id) => self.reader_page(&id, cx),
            Page::Interface => self.interface_page(cx),
            Page::Agent => self.agent_page(cx),
            Page::Updates => self.updates_page(cx),
        };
        h_flex()
            .size_full()
            .track_focus(&self.focus)
            .child(self.nav(cx))
            .child(
                div()
                    .id("settings-page")
                    .flex_1()
                    .min_w_0()
                    .h_full()
                    .overflow_y_scroll()
                    .child(content),
            )
    }
}
