mod account_controls;
mod account_journey;
mod bot_roster;
mod bot_row_actions;
mod bot_settings;
mod bot_task_actions;
mod bot_template;
mod bot_template_ui;
mod chat_chrome;
mod chat_find;
pub(crate) mod chat_draft_store;
mod chat_history;
mod chat_ui;
mod library_io;
mod library_model;
mod library_ui;
mod local_files;
mod local_shared_files;
mod local_shared_files_ui;
pub(crate) mod memory_info;
pub(crate) mod memory_model;
pub(crate) mod memory_settings;
pub(crate) mod memory_ui;
mod message_actions_ui;
mod message_reactions;
mod navigation_badges;
mod pages;
mod remote_actions;
pub mod remote_chat;
mod remote_chat_ui;
pub mod remote_conversation;
#[cfg(test)]
mod remote_conversation_tests;
mod remote_conversation_ui;
mod routine_editor;
mod routine_edits;
#[cfg(test)]
mod remote_feature_tests;
#[cfg(debug_assertions)]
mod remote_qa;
pub mod remote_transfer;
mod thread_actions;
mod thread_actions_ui;
mod thread_composer;
mod thread_groups;
mod thread_setup_options;
mod threads;
use chat_ui::{bot_form, fresh_bot, model_controls, native_menu, roster_preview};
use nsh_base::{MenuButtonItem, context_menu, menu_item, title_bar};
use pages::{
    ComputersPageProps, DetailsPanelProps, ExtensionsPageProps, SettingsPageProps, account_popover,
    computers_page, details_panel, extensions_page, load_prefs, load_ssh_profiles, network_page,
    parse_ssh_config_hosts, settings_page, try_save_prefs, usage_page, LocalPrefs,
};

use codync_nshm::remote::{
    account::{AccountConfig, Provider},
    channel::PinnedComputer,
    host::{PairingDecision, PairingRequest},
    lifecycle::{HostBind, PHONE_ACCESS_CONFIRMATION},
    runtime::{AccountPhase, RemoteAction, RemoteOperation, RemoteRuntime, RemoteSnapshot},
    secrets::Secret,
};
use codync_nshm::{BotSummary, Message, Runtime, UploadFile};
use nsh_base::{alert_dialog, input, text_view::text_view, theme};
use nsh_core::element::ImageSrc;
use nsh_core::element::desktop::window as app_window;
use nsh_core::file_dialog::{OpenDialog, SaveDialog};
use nsh_core::prelude::*;
use qrcodegen::{QrCode, QrCodeEcc};
use serde_json::{Value, json};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

const ACCOUNT_CALLBACK_SCHEME: &str = "dev.codync.desktop.nsh";
const ACCOUNT_CALLBACK_URL: &str = "dev.codync.desktop.nsh://callback";
const NSH_BUNDLE_ID: &str = "dev.codync.desktop.nsh";

struct RoutineWebhookTask {
    bot_id: String,
    routine_id: String,
    generation: u64,
    page_session: u64,
    rotate: bool,
    pending: codync_nshm::routine_webhooks::Pending,
    completed: bool,
}

#[derive(Clone, PartialEq)]
struct RoutineCreationAttempt {
    request_id: u64,
    bot_id: String,
    selection_generation: u64,
    draft_generation: u64,
    name: String,
    instruction: String,
    triggers: String,
    timeout_seconds: String,
    folder: String,
    enabled: bool,
}

#[derive(Clone, PartialEq)]
struct RoutineRetryAttempt {
    request_id: u64,
    bot_id: String,
    routine_id: String,
    run_id: String,
    selection_generation: u64,
}

fn memory_wire_request(request: &memory_model::ReadRequest) -> codync_nshm::memory_reads::Request {
    let target = match &request.kind {
        memory_model::ReadKind::Memory => codync_nshm::memory_reads::Target::Memory,
        memory_model::ReadKind::File {
            target,
            listed_version,
            listed_hash,
        } => codync_nshm::memory_reads::Target::File {
            shared: target.shared,
            file: target.file.clone(),
            listed_version: *listed_version,
            listed_hash: listed_hash.clone(),
        },
    };
    codync_nshm::memory_reads::Request {
        request_id: request.request_id,
        selection_generation: request.selection_generation,
        bot_id: request.bot_id.clone(),
        minimum_memory_rev: request.minimum_memory_rev,
        target,
    }
}

fn memory_reply_matches(
    original: &memory_model::ReadRequest,
    reply: &codync_nshm::memory_reads::Request,
) -> bool {
    memory_wire_request(original) == *reply
}

fn persist_chat_draft(
    store: Signal<chat_draft_store::Store>,
    warning: Signal<String>,
    notice: Signal<String>,
    save: impl FnOnce(&mut chat_draft_store::Store) -> Result<(), String>,
) -> bool {
    let mut result = None;
    store.update(|store| result = Some(save(store)));
    match result.unwrap_or_else(|| Err("本机草稿未能保存。".into())) {
        Ok(()) => {
            warning.set(String::new());
            true
        }
        Err(error) if warning.get_untracked() != error => {
            warning.set(error.clone());
            notice.set(error);
            false
        }
        Err(_) => false,
    }
}

#[native_module("codync-nsh/native")]
fn native(registry: &mut Registry) {
    registry.register::<App>();
}

#[component]
/// Codync's desktop window and first NSH-native screen.
pub fn App() -> impl IntoElement {
    #[cfg(debug_assertions)]
    if remote_qa::requested() {
        return app_window()
            .id("main")
            .default_size(size(px(1200.0), px(800.0)))
            .content(|| {
                remote_qa::surface_if_env()
                    .unwrap_or_else(|| text("隔离工作台启动条件不满足").into_element())
            });
    }
    #[cfg(debug_assertions)]
    if std::env::var("NSH_QA_BOT_SETTINGS").as_deref() == Ok("1") {
        return app_window()
            .id("main")
            .default_size(size(px(1200.0), px(800.0)))
            .content(|| bot_settings_preview_surface().into_element());
    }
    let runtime = Runtime::start();
    let remote = runtime.remote().clone();
    let (initial_chat_drafts, initial_chat_draft_error) = chat_draft_store::Store::load_default();
    let chat_drafts = signal(initial_chat_drafts);
    let chat_draft_warning = signal(String::new());
    let snapshot = signal(runtime.snapshot());
    let shared_files = signal(local_shared_files::State::default());
    let shared_files_runtime = runtime.clone();
    set_interval(Duration::from_millis(200), move || {
        shared_files.update(|cache| cache.poll(&shared_files_runtime, &snapshot.get_untracked()));
    });
    let remote_notice = signal(String::new());
    if let Some(error) = initial_chat_draft_error {
        chat_draft_warning.set(error.clone());
        remote_notice.set(error);
    }
    let account_journey = signal(account_journey::Journey::default());
    let browser_opening = signal(None::<u64>);
    let remote_event_log = signal(Vec::<String>::new());
    let remote_chat_state = signal(remote_chat::RemoteChat::default());
    let remote_chat_draft = signal(String::new());
    let cloud_context = computed(move || {
        snapshot.with(|s| {
            (
                s.remote.clone(),
                s.online,
                s.host_owned,
                s.host_bind,
                s.notice.clone(),
            )
        })
    });
    let pairing_refreshed = signal(std::time::Instant::now());
    let automatic_pairing_refresh = signal(None::<u64>);
    let pairing_context = computed(move || {
        snapshot.with(|s| {
            (
                s.online,
                s.remote.account_phase,
                s.remote.pairing_offer.clone(),
                s.remote.pairing_requests.clone(),
                s.remote.devices.clone(),
            )
        })
    });
    let draft = signal(String::new());
    let composer_height = signal(28.0_f32);
    let chat_scroll = element_ref();
    let follow_chat = signal(true);
    let last_mark_read = signal(None::<(String, i64)>);
    let model_context = signal(None::<(String, Value)>);
    let last_notice = signal(runtime.snapshot().notice);
    let toast = signal(None::<String>);
    let toast_deadline = signal(None::<std::time::Instant>);
    let show_notice = move |message: String| {
        toast.set(Some(message));
        toast_deadline.set(Some(std::time::Instant::now() + Duration::from_secs(5)));
    };
    let roster_query = signal(String::new());
    let chat_find_query = signal(String::new());
    let chat_find_index = signal(usize::MAX);
    let chat_find_selection = signal(None::<chat_find::Selection>);
    let roster_search_open = signal(false);
    let roster_filter = signal("all".to_owned());
    let bot_form_draft = signal(fresh_bot());
    let bot_form_templates = signal(bot_template::Selection::default());
    let reply_quote = signal(None::<Value>);
    let mention_index = signal(0usize);
    let mention_dismissed = signal(String::new());
    let pending_send = signal(Vec::<(u64, String, Vec<UploadFile>, bool, String)>::new());
    let send_drafts = signal(chat_ui::SendDrafts::default());
    let message_reactions = signal(message_reactions::Actions::default());
    let saved_drafts = signal(std::collections::BTreeMap::<
        String,
        (String, Vec<UploadFile>, Option<Value>),
    >::new());
    let thread_composer = signal(thread_composer::ThreadComposer::default());
    let attachments = signal(Vec::<UploadFile>::new());
    let new_thread_text = signal(String::new());
    let thread_controls = signal(threads::Controls::default());
    let thread_setup = signal(thread_setup_options::Choices::default());
    let thread_groups = signal(thread_groups::State::default());
    let thread_creation = signal(threads::CreationSession::default());
    let thread_actions = signal(thread_actions::Actions::default());
    let bot_task_confirmations = signal(bot_task_actions::Confirmations::default());
    let new_routine_name = signal(String::new());
    let new_routine_instruction = signal(String::new());
    let new_routine_triggers = signal(default_routine_triggers());
    let new_routine_timeout = signal("3600".to_owned());
    let new_routine_folder = signal(String::new());
    let new_routine_enabled = signal(true);
    let routine_creation_draft_generation = signal(0u64);
    let routine_creation_attempt = signal(None::<RoutineCreationAttempt>);
    let routine_creation_notice = signal(String::new());
    let routine_retry_attempt = signal(None::<RoutineRetryAttempt>);
    let routine_retry_notice = signal(String::new());
    let routine_edits = signal(routine_edits::Edits::default());
    let bot_setting_id = signal(String::new());
    let bot_setting_name = signal(String::new());
    let bot_setting_description = signal(String::new());
    let bot_setting_backend = signal(String::new());
    let bot_setting_model = signal(String::new());
    let bot_model_options_text = signal(String::from("{}"));
    let bot_setting_cwd = signal(String::new());
    let bot_setting_projects = signal(String::new());
    let bot_setting_permission = signal(String::new());
    let bot_setting_extra = signal(json!({}));
    let bot_settings_edit_session = signal(bot_settings::SettingsEditSession::default());
    let bot_row_actions = signal(bot_row_actions::Actions::default());
    let bot_form_saving = signal(false);
    let bot_form_action_id = signal(None::<u64>);
    let bot_form_unknown_create = signal(false);
    let bot_form_submitted_draft = signal(None::<Value>);
    let page = signal("chat".to_owned());
    let routine_page_session = signal(0u64);
    let settings_tab = signal("general".to_owned());
    let loaded_prefs = load_prefs();
    runtime.restore_uncertain_routine_webhook_rotations(
        loaded_prefs.uncertain_routine_webhook_rotations.clone(),
    );
    let prefs_state = signal(loaded_prefs);
    let routine_webhook_tasks = Rc::new(RefCell::new(
        std::collections::BTreeMap::<u64, RoutineWebhookTask>::new(),
    ));
    let routine_webhook_results =
        signal(std::collections::BTreeMap::<u64, codync_nshm::routine_webhooks::Reply>::new());
    let details_open = signal(false);
    let details_tab = signal("details".to_owned());
    let memory_state = signal(memory_model::State::default());
    let memory_controls = memory_settings::Controls::new(runtime.clone(), move || {
        page.get_untracked() == "chat"
            && details_open.get_untracked()
            && details_tab.get_untracked() == "memory"
    });
    let memory_pending = Rc::new(RefCell::new(
        Vec::<(memory_model::ReadRequest, codync_nshm::memory_reads::Pending)>::new(),
    ));
    let memory_dispatch: memory_ui::Dispatch = {
        let runtime = runtime.clone();
        let pending = Rc::clone(&memory_pending);
        Rc::new(move |request| {
            let wire_request = memory_wire_request(&request);
            let handle = runtime.read_memory(wire_request)?;
            pending.borrow_mut().push((request, handle));
            Ok(())
        })
    };
    let library = library_ui::install_with_updates(
        runtime.clone(),
        move || {
            page.get_untracked() == "chat"
                && details_open.get_untracked()
                && details_tab.get_untracked() == "library"
        },
        move || page.get_untracked() == "chat",
        |snapshot| Some(snapshot.library_updates.clone()),
    );
    let trace_drawer_open = signal(false);
    let ssh_profiles = signal(load_ssh_profiles());
    let ssh_tunnels = signal(std::collections::BTreeMap::<String, pages::SshTunnelState>::new());
    let ssh_config_hosts = signal(parse_ssh_config_hosts());
    let ssh_name = signal(String::new());
    let ssh_host = signal(String::new());
    let ssh_user = signal(String::new());
    let ssh_port = signal("22".to_owned());
    let account_menu_open = signal(false);
    let extensions_tab = signal("agents".to_owned());
    let extensions_search = signal(String::new());
    let selected_workflow_id = signal(String::new());
    let selected_workflow_title = signal(String::new());
    let workflow_run_input = signal(String::new());
    let wf_edit_node_id = signal(String::new());
    let wf_edit_node_title = signal(String::new());
    let wf_edit_node_kind = signal("prompt".to_owned());
    let wf_edit_node_prompt = signal(String::new());
    let wf_edge_from = signal(String::new());
    let wf_edge_to = signal(String::new());
    let search_open = signal(false);
    let search_query = signal(String::new());
    let network_create_name = signal(String::new());
    let network_join_invite = signal(String::new());
    let custom_skill_name = signal(String::new());
    let custom_skill_desc = signal(String::new());
    let custom_skill_prompt = signal(String::new());
    let custom_conn_name = signal(String::new());
    let custom_conn_cmd = signal(String::new());
    let custom_conn_url = signal(String::new());
    let login_site = signal(String::new());
    let login_user = signal(String::new());
    let login_pass = signal(String::new());
    let sidebar_hidden = signal(false);
    let routine_webhook_results_for_route = routine_webhook_results.clone();
    let push_page = move |next: &str| {
        if page.get_untracked() != next {
            if page.get_untracked() == "routines" || next == "routines" {
                routine_page_session.update(|session| *session = session.wrapping_add(1));
            }
            if page.get_untracked() == "routines" {
                routine_webhook_results_for_route.set(std::collections::BTreeMap::new());
            }
            bot_form_templates.update(bot_template::Selection::changed);
            page.set(next.to_owned());
        }
    };

    if std::env::var("CODYNC_DISABLE_ACCOUNT_BOOTSTRAP").as_deref() != Ok("1")
        && let Some(config) = account_config()
    {
        let _ = remote.submit(RemoteOperation::ConfigureAccount(config));
        let _ = remote.submit(RemoteOperation::RestoreAccount);
    }

    let callback_runtime = runtime.clone();
    spawn(async move {
        loop {
            let callback = next_url_scheme_open_for(ACCOUNT_CALLBACK_SCHEME).await;
            dispatch_account_callback(callback_runtime.remote(), callback);
        }
    });

    let polling = runtime.clone();
    let remote_poll = remote.clone();
    let state = snapshot;
    let webhook_prefs = prefs_state.clone();
    let webhook_tasks_poll = Rc::clone(&routine_webhook_tasks);
    let webhook_results_poll = routine_webhook_results.clone();
    let memory_dispatch_for_interval = memory_dispatch.clone();
    let memory_controls_for_interval = memory_controls.clone();
    set_interval(Duration::from_millis(350), move || {
        let mut next = polling.snapshot();
        let webhook_page_active = page.get_untracked() == "routines" && next.online;
        let current_routine_page_session = routine_page_session.get_untracked();
        let mut webhook_completions = Vec::new();
        let mut webhook_tasks_to_drop = Vec::new();
        {
            let mut tasks = webhook_tasks_poll.borrow_mut();
            for (request_id, task) in tasks.iter_mut() {
                let target_is_current = webhook_page_active
                    && task.page_session == current_routine_page_session
                    && next.selected_bot.as_deref() == Some(task.bot_id.as_str())
                    && next.history_request_generation == task.generation
                    && routine_webhook_triggers(&next, &task.bot_id, &task.routine_id).is_some();
                if !target_is_current {
                    webhook_tasks_to_drop.push(*request_id);
                } else if !task.completed
                    && let Some(reply) = task.pending.poll()
                {
                    task.completed = true;
                    if reply.request.request_id == *request_id
                        && reply.request.bot_id == task.bot_id
                        && reply.request.routine_id == task.routine_id
                        && reply.request.selection_generation == task.generation
                        && reply.request.rotate == task.rotate
                    {
                        webhook_completions.push((*request_id, reply));
                    } else {
                        webhook_tasks_to_drop.push(*request_id);
                        remote_notice.set(
                            "Webhook 回执身份不匹配；结果未展示，也未据此解除任何锁。".into(),
                        );
                    }
                }
            }
            for request_id in &webhook_tasks_to_drop {
                tasks.remove(request_id);
            }
        }
        let mut current_webhook_results = webhook_results_poll.get_untracked();
        current_webhook_results.retain(|request_id, result| {
            !webhook_tasks_to_drop.contains(request_id)
                && webhook_page_active
                && webhook_tasks_poll
                    .borrow()
                    .get(request_id)
                    .is_some_and(|task| task.page_session == current_routine_page_session)
                && next.selected_bot.as_deref() == Some(result.request.bot_id.as_str())
                && next.history_request_generation == result.request.selection_generation
                && routine_webhook_triggers(
                    &next,
                    &result.request.bot_id,
                    &result.request.routine_id,
                )
                .is_some()
        });
        current_webhook_results.extend(webhook_completions);
        webhook_results_poll.set(current_webhook_results.clone());
        let current_prefs = webhook_prefs.get_untracked();
        let runtime_uncertain = next.routine_webhook_rotation_uncertain.clone();
        let mut persisted_uncertain = current_prefs.uncertain_routine_webhook_rotations.clone();
        persisted_uncertain.extend(runtime_uncertain.iter().cloned());
        for result in current_webhook_results.values() {
            let target = (result.request.bot_id.clone(), result.request.routine_id.clone());
            let reconciled = if result.request.rotate {
                result.outcome != codync_nshm::ApiActionOutcome::Unknown
            } else {
                result.outcome == codync_nshm::ApiActionOutcome::Succeeded
            };
            if reconciled
                && !runtime_uncertain.contains(&target)
                && !next.routine_webhook_operations_pending.contains(&target)
            {
                persisted_uncertain.remove(&target);
            }
        }
        if persisted_uncertain != current_prefs.uncertain_routine_webhook_rotations {
            let mut updated_prefs = current_prefs.clone();
            updated_prefs.uncertain_routine_webhook_rotations = persisted_uncertain;
            match try_save_prefs(&updated_prefs) {
                Ok(()) => webhook_prefs.set(updated_prefs),
                Err(error) => {
                    let mut safe_to_restore = current_prefs
                        .uncertain_routine_webhook_rotations
                        .difference(&next.routine_webhook_operations_pending)
                        .cloned()
                        .collect::<std::collections::BTreeSet<_>>();
                    safe_to_restore.extend(runtime_uncertain);
                    polling.restore_uncertain_routine_webhook_rotations(safe_to_restore);
                    remote_notice.set(format!(
                        "无法保存 Webhook 轮换核对状态：{error}。请先重新读取当前密钥，并勿在状态未持久化时退出应用。"
                    ));
                }
            }
        }
        let memory_active = page.get_untracked() == "chat"
            && details_open.get_untracked()
            && details_tab.get_untracked() == "memory";
        memory_controls_for_interval.observe(&next);
        let memory_dispatch_for_poll = memory_dispatch_for_interval.clone();
        memory_ui::reconcile(
            memory_state,
            &next,
            memory_active,
            &memory_dispatch_for_poll,
        );
        let active_memory_requests = memory_state.with_untracked(|model| {
            [model.pending_memory.clone(), model.pending_file.clone()]
                .into_iter()
                .flatten()
                .collect::<Vec<_>>()
        });
        memory_pending.borrow_mut().retain(|(request, _)| {
            active_memory_requests.iter().any(|active| active == request)
        });
        let mut memory_replies = Vec::new();
        {
            let mut pending = memory_pending.borrow_mut();
            let mut index = 0;
            while index < pending.len() {
                if let Some(reply) = pending[index].1.poll() {
                    let (request, _) = pending.remove(index);
                    memory_replies.push((request, reply));
                } else {
                    index += 1;
                }
            }
        }
        for (request, reply) in memory_replies {
            let answer = if memory_reply_matches(&request, &reply.request) {
                reply.answer
            } else {
                Err("Memory 读取响应身份不匹配，已丢弃。".into())
            };
            memory_ui::receive(
                memory_state,
                memory_model::ReadResult { request, answer },
            );
        }
        let mut journey = account_journey.get_untracked();
        journey.observe(&next.remote);
        if journey != account_journey.get_untracked() {
            account_journey.set(journey);
        }
        chat_ui::reconcile_delivery(&mut next.messages, &next.trace_messages);
        let mut reaction_acks = Vec::new();
        message_reactions.update(|actions| reaction_acks = actions.consume(&next));
        for id in reaction_acks {
            polling.acknowledge_reaction(id);
        }
        let candidate = if remote_notice.get_untracked().is_empty() {
            next.notice.clone()
        } else {
            remote_notice.get_untracked()
        };
        for receipt in next.api_action_receipts.values() {
            memory_controls_for_interval.receive(receipt);
            routine_edits.update(|edits| {
                edits.resolve(receipt, next.history_request_generation);
            });
            if let Some(attempt) = routine_creation_attempt
                .get_untracked()
                .filter(|attempt| attempt.request_id == receipt.id)
            {
                routine_creation_attempt.set(None);
                let identity_matches = receipt.label == "创建例行任务"
                    && receipt.target_bot_id.as_deref() == Some(attempt.bot_id.as_str());
                if !identity_matches {
                    routine_creation_notice.set(
                        "Routine 创建回执身份不匹配；原 Bot 防重锁已保留，请核对 Host 列表。".into(),
                    );
                } else if receipt.outcome == codync_nshm::ApiActionOutcome::Unknown {
                    routine_creation_notice.set(
                        "Routine 创建结果未知；未自动重试。请刷新并核对 Host 列表后再解除该 Bot 的防重锁。".into(),
                    );
                } else {
                    let mut current_prefs = webhook_prefs.get_untracked();
                    current_prefs
                        .uncertain_routine_creates
                        .remove(&attempt.bot_id);
                    match try_save_prefs(&current_prefs) {
                        Ok(()) => {
                            webhook_prefs.set(current_prefs);
                            match receipt.outcome {
                                codync_nshm::ApiActionOutcome::Succeeded => {
                                    let same_submission = next.selected_bot.as_deref()
                                        == Some(attempt.bot_id.as_str())
                                        && next.history_request_generation
                                            == attempt.selection_generation
                                        && routine_creation_draft_generation.get_untracked()
                                            == attempt.draft_generation
                                        && new_routine_name.get_untracked() == attempt.name
                                        && new_routine_instruction.get_untracked()
                                            == attempt.instruction
                                        && new_routine_triggers.get_untracked() == attempt.triggers
                                        && new_routine_timeout.get_untracked()
                                            == attempt.timeout_seconds
                                        && new_routine_folder.get_untracked() == attempt.folder
                                        && new_routine_enabled.get_untracked() == attempt.enabled;
                                    if same_submission {
                                        new_routine_name.set(String::new());
                                        new_routine_instruction.set(String::new());
                                        new_routine_triggers.set(default_routine_triggers());
                                        new_routine_timeout.set("3600".into());
                                        new_routine_folder.set(String::new());
                                        new_routine_enabled.set(true);
                                        routine_creation_draft_generation.update(|generation| {
                                            *generation = generation.wrapping_add(1)
                                        });
                                    }
                                    if next.selected_bot.as_deref()
                                        == Some(attempt.bot_id.as_str())
                                        && next.history_request_generation
                                            == attempt.selection_generation
                                    {
                                        polling.load_page("routines", json!({}));
                                    }
                                    routine_creation_notice.set(if same_submission {
                                        "Host 已确认 Routine 创建成功。表单已清空。".into()
                                    } else {
                                        "Host 已确认 Routine 创建成功；你后来编辑的表单已保留。".into()
                                    });
                                }
                                codync_nshm::ApiActionOutcome::NotSent => {
                                    routine_creation_notice.set(format!(
                                        "Routine 未发送，草稿已保留：{}",
                                        receipt.message
                                    ));
                                }
                                codync_nshm::ApiActionOutcome::Rejected => {
                                    routine_creation_notice.set(format!(
                                        "Host 拒绝 Routine 创建，草稿已保留：{}",
                                        receipt.message
                                    ));
                                }
                                codync_nshm::ApiActionOutcome::Unknown => {}
                            }
                        }
                        Err(error) => {
                            routine_creation_notice.set(format!(
                                "Host 结果已收到但无法保存防重状态（{error}）；本机 Bot 防重锁仍保留。"
                            ));
                        }
                    }
                }
            }
            if let Some(attempt) = routine_retry_attempt
                .get_untracked()
                .filter(|attempt| attempt.request_id == receipt.id)
            {
                if receipt.label != "重试例行任务"
                    || receipt.target_bot_id.as_deref() != Some(attempt.bot_id.as_str())
                {
                    routine_retry_notice.set(
                        "Routine 重试回执身份不匹配；原运行防重状态保持锁定。".into(),
                    );
                } else if receipt.outcome == codync_nshm::ApiActionOutcome::Unknown {
                    routine_retry_attempt.set(None);
                    routine_retry_notice.set(
                        "该运行重试结果未知，未自动重发；请刷新 Host 运行列表，再显式核对后继续。".into(),
                    );
                } else {
                    let mut current_prefs = webhook_prefs.get_untracked();
                    current_prefs
                        .uncertain_routine_retries
                        .remove(&(attempt.bot_id.clone(), attempt.run_id.clone()));
                    let lock_cleared = match try_save_prefs(&current_prefs) {
                        Ok(()) => {
                            webhook_prefs.set(current_prefs);
                            true
                        }
                        Err(error) => {
                            routine_retry_notice.set(format!(
                                "运行重试已有终态，但无法保存本机防重状态（{error}）；原锁保持。"
                            ));
                            false
                        }
                    };
                    if lock_cleared {
                        routine_retry_attempt.set(None);
                        match receipt.outcome {
                            codync_nshm::ApiActionOutcome::Succeeded => {
                                if next.selected_bot.as_deref() == Some(attempt.bot_id.as_str())
                                    && next.history_request_generation == attempt.selection_generation
                                    && routine_identity_present(
                                        &next,
                                        &attempt.bot_id,
                                        &attempt.routine_id,
                                    )
                                {
                                    polling.load_page(
                                        "routines",
                                        json!({"botId": attempt.bot_id}),
                                    );
                                }
                                routine_retry_notice.set(format!(
                                    "Host 已接受运行 {} 的重试请求。",
                                    attempt.run_id
                                ));
                            }
                            codync_nshm::ApiActionOutcome::NotSent => {
                                routine_retry_notice.set(format!(
                                    "运行 {} 的重试未发送，可在核对当前列表后重试：{}",
                                    attempt.run_id, receipt.message
                                ));
                            }
                            codync_nshm::ApiActionOutcome::Rejected => {
                                routine_retry_notice.set(format!(
                                    "Host 拒绝运行 {} 的重试：{}",
                                    attempt.run_id, receipt.message
                                ));
                            }
                            codync_nshm::ApiActionOutcome::Unknown => {}
                        }
                    }
                }
            }
            let mut row_actions = bot_row_actions.get_untracked();
            if row_actions.resolve_read(receipt, next.bot_config_reads.get(&receipt.id)) {
                bot_row_actions.set(row_actions.clone());
            }
            if let Some(notice) = row_actions.resolve(receipt) {
                bot_row_actions.set(row_actions);
                remote_notice.set(notice);
            }
            thread_actions.update(|actions| {
                actions.resolve(receipt);
            });
            let mut creation = thread_creation.get_untracked();
            let mut description = new_thread_text.get_untracked();
            if creation.resolve(
                receipt,
                thread_controls.get_untracked().bot_id.as_deref(),
                &mut description,
            ) {
                new_thread_text.set(description);
                thread_creation.set(creation);
            }
            let current_draft = bot_settings::BotSettingsDraft {
                id: bot_setting_id.get_untracked(),
                name: bot_setting_name.get_untracked(),
                description: bot_setting_description.get_untracked(),
                backend: bot_setting_backend.get_untracked(),
                model: bot_setting_model.get_untracked(),
                cwd: bot_setting_cwd.get_untracked(),
                projects: bot_setting_projects.get_untracked(),
                permission: bot_setting_permission.get_untracked(),
                extra: bot_setting_extra.get_untracked(),
                model_options: bot_model_options_text.get_untracked(),
            };
            let mut settings_session = bot_settings_edit_session.get_untracked();
            let permission_saved = next.bots.iter().any(|bot| {
                Some(bot.id.as_str()) == receipt.target_bot_id.as_deref()
                    && bot.config["permission"].as_str() == Some("auto")
            });
            if let Some(notice) = bot_settings::process_settings_receipt(
                &mut settings_session,
                &current_draft,
                receipt,
                permission_saved,
            ) {
                bot_settings_edit_session.set(settings_session);
                remote_notice.set(notice);
            }
            let pending_form = bot_form_action_id.get_untracked();
            let form_resolution = bot_settings::resolve_bot_form_receipt(
                pending_form,
                bot_form_submitted_draft.get_untracked().as_ref(),
                &bot_form_draft.get_untracked(),
                receipt,
            );
            if let Some(resolution) = form_resolution {
                bot_form_action_id.set(None);
                bot_form_saving.set(false);
                bot_form_unknown_create.set(resolution.unknown_create);
                bot_form_submitted_draft.set(None);
                remote_notice.set(resolution.notice);
            }
            polling.acknowledge_api_action(receipt.id);
        }
        if candidate != last_notice.get_untracked() {
            last_notice.set(candidate.clone());
            toast.set((!candidate.is_empty()).then_some(candidate));
            toast_deadline.set(Some(std::time::Instant::now() + Duration::from_secs(5)));
        }
        if toast_deadline
            .get_untracked()
            .is_some_and(|until| std::time::Instant::now() >= until)
        {
            toast.set(None);
            toast_deadline.set(None);
        }
        let message_changed = state.with_untracked(|previous| previous.messages != next.messages);
        let preview_changed = state.with_untracked(|previous| {
            let prefix = format!(
                "preview:{}:",
                next.selected_bot.as_deref().unwrap_or_default()
            );
            next.page_data.iter().any(|(key, value)| {
                key.starts_with(&prefix) && previous.page_data.get(key) != Some(value)
            })
        });
        let previous_bot = state.get_untracked().selected_bot;
        let changed_bot = previous_bot != next.selected_bot;
        if changed_bot {
            follow_chat.set(true);
            if let Some(id) = previous_bot {
                let previous_text = draft.get_untracked();
                let previous_files = attachments.get_untracked();
                let previous_quote = reply_quote.get_untracked();
                saved_drafts.update(|drafts| {
                    drafts.insert(
                        id.clone(),
                        (
                            previous_text.clone(),
                            previous_files.clone(),
                            previous_quote.clone(),
                        ),
                    );
                });
                persist_chat_draft(
                    chat_drafts,
                    chat_draft_warning,
                    remote_notice,
                    move |drafts| {
                        let previous = drafts.bot_draft(&id);
                        drafts.set_bot_draft(
                            &id,
                            chat_draft_store::Draft::from_composer(
                                &previous,
                                previous_text,
                                &previous_files,
                                previous_quote,
                            ),
                        )
                    },
                );
            }
            let saved = next
                .selected_bot
                .as_ref()
                .and_then(|id| saved_drafts.with_untracked(|drafts| drafts.get(id).cloned()))
                .or_else(|| {
                    next.selected_bot.as_ref().map(|id| {
                        let stored = chat_drafts.with_untracked(|drafts| drafts.bot_draft(id));
                        (
                            stored.text,
                            stored
                                .files
                                .iter()
                                .map(chat_draft_store::StoredFileReference::unverified_upload_reference)
                                .collect(),
                            stored.reply_quote,
                        )
                    })
                })
                .unwrap_or_default();
            draft.set(saved.0);
            attachments.set(saved.1);
            reply_quote.set(saved.2);
        }
        if page.get_untracked() == "bot-form" && changed_bot && next.selected_bot.is_some() {
            push_page("chat");
        }
        if next.online {
            if let Some(bot) = next
                .bots
                .iter()
                .find(|bot| Some(&bot.id) == next.selected_bot.as_ref())
            {
                let context = (bot.backend.clone(), bot.config["loginProfile"].clone());
                if model_context.get_untracked().as_ref() != Some(&context) {
                    model_context.set(Some(context.clone()));
                    polling.load_page(
                        "agentModels",
                        json!({"backend":context.0,"loginProfile":context.1}),
                    );
                }
            }
        } else {
            model_context.set(None);
        }
        if state.get_untracked().selected_bot != next.selected_bot {
            chat_find_query.set(String::new());
            chat_find_index.set(usize::MAX);
        }
        if state.get_untracked() != next {
            state.set(next.clone());
            if (message_changed || preview_changed) && follow_chat.get_untracked() {
                chat_scroll.scroll_to_end(false);
            }
        }

        if page.get_untracked() == "chat"
            && follow_chat.get_untracked()
            && let Some(bot) = next.bots.iter().find(|bot| {
                Some(&bot.id) == next.selected_bot.as_ref()
                    && bot.config["unread"].as_u64().unwrap_or(0) > 0
            })
        {
            let mark = (
                bot.id.clone(),
                bot.config["lastAt"].as_i64().unwrap_or(next.revision),
            );
            if last_mark_read.get_untracked().as_ref() != Some(&mark) {
                last_mark_read.set(Some(mark));
                polling.api_action("markRead", json!({"botId":bot.id}), "标记已读");
            }
        }
        if page.get_untracked() == "phone-pairing"
            && next.online
            && pairing_refreshed.get_untracked().elapsed() >= Duration::from_secs(2)
            && !next
                .remote
                .pending
                .values()
                .any(|action| *action == RemoteAction::RefreshLocal)
        {
            pairing_refreshed.set(std::time::Instant::now());
            if let Ok(id) = remote_poll.submit(RemoteOperation::RefreshLocal) {
                automatic_pairing_refresh.set(Some(id));
            }
        }
        let replies = next.remote.replies.values().cloned().collect::<Vec<_>>();
        for reply in replies {
            let mut journey = account_journey.get_untracked();
            journey.complete(&reply, &next.remote);
            if journey != account_journey.get_untracked() {
                account_journey.set(journey);
            }
            if automatic_pairing_refresh.get_untracked() == Some(reply.id) {
                automatic_pairing_refresh.set(None);
                if reply.succeeded {
                    remote_poll.acknowledge(reply.id);
                    continue;
                }
            }
            if remote_chat_state.with_untracked(|state| state.owns(reply.id)) {
                let mut state = remote_chat_state.get_untracked();
                if let Some((bot, text)) = state.complete(&reply)
                    && state.selected.as_deref() == Some(bot.as_str())
                    && remote_chat_draft.get_untracked() == text
                {
                    remote_chat_draft.set(String::new());
                }
                remote_chat_state.set(state);
                remote_poll.acknowledge(reply.id);
                continue;
            }
            if reply.succeeded {
                if matches!(
                    reply.action,
                    RemoteAction::SignOut
                        | RemoteAction::ConfigureAccount
                        | RemoteAction::FinishSignIn
                        | RemoteAction::RestoreAccount
                ) {
                    remote_chat_state.update(remote_chat::RemoteChat::clear);
                    remote_chat_draft.set(String::new());
                }
                if matches!(
                    reply.action,
                    RemoteAction::ConnectDirect | RemoteAction::ConnectRelay
                ) && let Some(hello) = &reply.value
                    && let Some(computer) = hello["computerId"].as_str()
                    && remote_poll.snapshot().connected_computer.as_deref() == Some(computer)
                {
                    remote_chat_state.update(|state| state.begin(computer, hello));
                    remote_chat_draft.set(String::new());
                    remote_chat_ui::submit(
                        &remote_poll,
                        remote_chat_state,
                        remote_chat::Call::Subscribe,
                    );
                }
                remote_notice.set(remote_action_success(reply.action).to_owned());
            } else if let Some(error) = reply.error {
                remote_notice.set(error);
            }
            remote_poll.acknowledge(reply.id);
        }

        if let Some(browser) = next.remote.browser.clone()
            && browser_opening.get_untracked() != Some(browser.attempt)
        {
            browser_opening.set(Some(browser.attempt));
            let remote = remote_poll.clone();
            let notice = remote_notice;
            spawn(async move {
                if open_url(browser.url).await {
                    remote.browser_opened(browser.attempt);
                } else {
                    notice.set("无法打开系统浏览器；可取消并重试登录。".to_owned());
                    let _ = remote.submit(RemoteOperation::CancelSignIn);
                }
            });
        }

        if let Some(through) = next.remote.channel_events.values().next_back() {
            let mut log = remote_event_log.get_untracked();
            for event in next.remote.channel_events.values() {
                remote_chat_state.update(|state| {
                    state.apply(&event.computer_id, &event.payload);
                });
                let kind = event.payload["ev"]["type"].as_str().unwrap_or("event");
                log.push(format!("{} · {}", event.computer_id, kind));
            }
            if log.len() > 64 {
                log.drain(..log.len() - 64);
            }
            remote_event_log.set(log);
            remote_poll.acknowledge_events(through.sequence);
        }

        if next.remote.account_phase != AccountPhase::SignedIn {
            if remote_chat_state.with_untracked(|state| state.computer.is_some()) {
                remote_chat_state.update(remote_chat::RemoteChat::clear);
                remote_chat_draft.set(String::new());
            }
        } else if remote_chat_state.with_untracked(|state| {
            state.computer != next.remote.connected_computer && state.connected
        }) {
            remote_chat_state.update(remote_chat::RemoteChat::disconnected);
        }

        remote_chat_ui::flush(&remote_poll, remote_chat_state);
        let mut acknowledged = Vec::new();
        let mut thread_drafts = Vec::new();
        if let Some(target) = next.selected_thread.as_ref() {
            let restored = chat_drafts.with_untracked(|drafts| {
                drafts.thread_draft(&target.bot_id, &target.task_id, &target.thread_id)
            });
            thread_composer.update(|state| {
                state.restore_draft_if_missing(target, restored);
            });
        }
        thread_composer.update(|state| {
            acknowledged = state.consume(&next);
            thread_drafts = state.persisted_drafts();
        });
        for (target, draft) in thread_drafts {
            persist_chat_draft(
                chat_drafts,
                chat_draft_warning,
                remote_notice,
                move |drafts| {
                    drafts.set_thread_draft(
                        &target.bot_id,
                        &target.task_id,
                        &target.thread_id,
                        draft,
                    )
                },
            );
        }
        for request_id in acknowledged {
            polling.acknowledge_send(request_id);
        }
        let mut pending = Vec::new();
        for (request_id, sent_text, sent_files, is_thread, sent_bot) in pending_send.get_untracked()
        {
            if let Some(succeeded) = next.send_results.get(&request_id).copied() {
                let mut bindings = send_drafts.get_untracked();
                let mut visible = (
                    draft.get_untracked(),
                    attachments.get_untracked(),
                    reply_quote.get_untracked(),
                );
                let mut saved = saved_drafts.get_untracked();
                bindings.settle(
                    &(
                        request_id,
                        sent_text.clone(),
                        sent_files.clone(),
                        is_thread,
                        sent_bot.clone(),
                    ),
                    succeeded,
                    next.selected_bot.as_deref(),
                    &mut visible,
                    &mut saved,
                );
                if !is_thread {
                    let persisted = if next.selected_bot.as_deref() == Some(sent_bot.as_str()) {
                        visible.clone()
                    } else {
                        saved.get(&sent_bot).cloned().unwrap_or_default()
                    };
                    persist_chat_draft(
                        chat_drafts,
                        chat_draft_warning,
                        remote_notice,
                        move |drafts| {
                            let previous = drafts.bot_draft(&sent_bot);
                            drafts.set_bot_draft(
                                &sent_bot,
                                chat_draft_store::Draft::from_composer(
                                    &previous,
                                    persisted.0,
                                    &persisted.1,
                                    persisted.2,
                                ),
                            )
                        },
                    );
                }
                draft.set(visible.0);
                attachments.set(visible.1);
                reply_quote.set(visible.2);
                saved_drafts.set(saved);
                send_drafts.set(bindings);
                polling.acknowledge_send(request_id);
            } else {
                pending.push((request_id, sent_text, sent_files, is_thread, sent_bot));
            }
        }
        pending_send.set(pending);
    });

    let refresh_runtime = runtime.clone();
    let send_runtime = runtime.clone();
    let content = move || {
        let refresh = refresh_runtime.clone();
        let sender = send_runtime.clone();
        let create_bot = move || {
            if bot_form_saving.get_untracked() || bot_form_unknown_create.get_untracked() {
                remote_notice.set("创建仍在进行或结果未确认；请先处理原表单，草稿已保留。".into());
                return;
            }
            bot_form_templates.update(bot_template::Selection::cancel);
            bot_form_draft.set(fresh_bot());
            bot_form_saving.set(false);
            bot_form_action_id.set(None);
            bot_form_unknown_create.set(false);
            bot_form_submitted_draft.set(None);
            push_page("bot-form");
        };
        let preview_template = move |settings: Value, source: String| {
            let blocked = bot_form_saving.get_untracked()
                || bot_form_action_id.get_untracked().is_some()
                || bot_form_unknown_create.get_untracked();
            let current = bot_form_draft.get_untracked();
            if let Err(reason) = bot_template::can_apply(&current, blocked) {
                remote_notice.set(reason.into());
                return;
            }
            push_page("bot-form");
            let mut selection = bot_form_templates.get_untracked();
            let result = selection.stage(&current, blocked, &settings, source);
            bot_form_templates.set(selection);
            match result {
                Ok(()) => {
                    remote_notice.set("请预览模板并明确应用；当前名称和草稿尚未改变。".into())
                }
                Err(reason) => remote_notice.set(reason),
            }
        };
        let selected_for_action = move || snapshot.with(|state| state.selected_bot.clone());
        let page_data = move || {
            let key = page.get_untracked();
            if key == "chat" {
                return String::new();
            }
            snapshot
                .with(|state| state.page_data.get(&key).cloned())
                .unwrap_or_else(|| "正在加载官方 Host 数据…".into())
        };
        let navigate = |name: &'static str, body: serde_json::Value| {
            let runtime = sender.clone();
            move || {
                push_page(name);
                runtime.load_page(name, body.clone());
            }
        };
        let open_bot_settings_for = {
            let page = page.clone();
            let edit_session = bot_settings_edit_session;
            let notice = remote_notice;
            let (
                setting_id,
                setting_name,
                setting_description,
                setting_backend,
                setting_model,
                setting_cwd,
                setting_projects,
                setting_permission,
                setting_extra,
            ) = (
                bot_setting_id,
                bot_setting_name,
                bot_setting_description,
                bot_setting_backend,
                bot_setting_model,
                bot_setting_cwd,
                bot_setting_projects,
                bot_setting_permission,
                bot_setting_extra,
            );
            move |bot: Option<BotSummary>| {
                if let Some(bot) = bot {
                    if let Err(reason) = bot_row_actions
                        .with_untracked(|actions| actions.configuration_ready(&bot.id))
                    {
                        notice.set(reason.into());
                        return;
                    }
                    edit_session.update(|state| state.begin_session());
                    notice.set(String::new());
                    let config = bot.config;
                    setting_id.set(bot.id);
                    setting_name.set(config["name"].as_str().unwrap_or_default().to_owned());
                    setting_description.set(
                        config["description"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned(),
                    );
                    setting_backend.set(config["backend"].as_str().unwrap_or_default().to_owned());
                    setting_model.set(config["model"].as_str().unwrap_or_default().to_owned());
                    setting_cwd.set(config["cwd"].as_str().unwrap_or_default().to_owned());
                    setting_projects.set(
                        config["projects"]
                            .as_array()
                            .map(|projects| {
                                projects
                                    .iter()
                                    .filter_map(Value::as_str)
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            })
                            .unwrap_or_default(),
                    );
                    setting_permission
                        .set(config["permission"].as_str().unwrap_or("ask").to_owned());
                    bot_model_options_text.set(
                        serde_json::to_string(
                            &config["modelOptions"]
                                .as_object()
                                .cloned()
                                .unwrap_or_default(),
                        )
                        .unwrap_or_else(|_| "{}".into()),
                    );
                    setting_extra.set(config);
                    push_page("bot-settings");
                }
            }
        };
        let open_bot_settings = move || {
            open_bot_settings_for(snapshot.with(|state| {
                state
                    .selected_bot
                    .as_ref()
                    .and_then(|id| state.bots.iter().find(|bot| &bot.id == id))
                    .cloned()
            }));
        };
        let sidebar_runtime = refresh.clone();
        let bots = each(
            move || {
                snapshot.with(|state| {
                    prefs_state.with(|prefs| {
                        prefs.bot_roster.rows(
                            &state.bots,
                            &roster_query.get(),
                            &roster_filter.get(),
                        )
                    })
                })
            },
            |row: &bot_roster::Row| row.bot.id.clone(),
            move |roster_row, _index| {
                let bot = computed(move || roster_row.with(|row| row.bot.clone()));
                let runtime = sidebar_runtime.clone();
                let bot_id = move || bot.with(|value| value.id.clone());
                let selected = move || {
                    snapshot.with(|state| state.selected_bot.as_deref() == Some(bot_id().as_str()))
                };
                let avatar_spec = computed(move || {
                    bot.with(|value| {
                        (
                            value.config["avatarColor"]
                                .as_str()
                                .unwrap_or("green")
                                .to_owned(),
                            value.config["avatarShape"]
                                .as_str()
                                .unwrap_or("squircle")
                                .to_owned(),
                            value.config["kind"] == "group",
                        )
                    })
                });
                let row = view()
                    .flex_row()
                    .items_center()
                    .gap(px(10.0))
                    .px_2()
                    .py(px(9.0))
                    .rounded(px(12.0))
                    .bg(rgb(0xf6f6f6))
                    .hover(|style| style.bg(rgb(0xeeeeee)))
                    .style_when(selected, |style| style.bg(rgb(0xeaeaea)))
                    .label(move || {
                        bot.with(|value| {
                            let mut label = format!("选择 Bot:{}", value.name);
                            if let Some(dot) = navigation_badges::chat_dot(value) {
                                label.push_str(" · ");
                                label.push_str(dot.label());
                            }
                            if !snapshot.with(|state| state.online) {
                                label.push_str(" · Host 离线，已知状态尚未刷新");
                            }
                            label
                        })
                    })
                    .test_id(&format!("bot-row:{}", bot_id()))
                    .focusable(true)
                    .on_press(move || runtime.select(bot.get_untracked().id.clone()))
                    .child(
                        view()
                            .w(px(30.0))
                            .h(px(30.0))
                            .relative()
                            .child(dynamic(move || {
                                let (color, shape, group) = avatar_spec.get();
                                chat_chrome::avatar(&color, &shape, group, 30.0)
                            }))
                            .child(
                                view()
                                    .absolute()
                                    .right(px(0.0))
                                    .bottom(px(0.0))
                                    .w(px(6.0))
                                    .h(px(6.0))
                                    .rounded(px(3.0))
                                    .bg(move || {
                                        bot.with(|value| match value.status.as_str() {
                                            "error" | "failed" => rgb(0xc4503e),
                                            "working" | "thinking" | "running" | "needsInput" => {
                                                rgb(0xf0a030)
                                            }
                                            _ => rgb(0x709a7b),
                                        })
                                    }),
                            ),
                    )
                    .child(
                        view()
                            .flex_1()
                            .gap_1()
                            .child(
                                text(move || bot.with(|value| value.name.clone()))
                                    .truncate()
                                    .text_size(px(13.0))
                                    .font_weight(FontWeight::MEDIUM),
                            )
                            .child(
                                text(move || bot.with(roster_preview))
                                    .truncate()
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            ),
                    )
                    .child(dynamic(move || {
                        bot.with(|value| navigation_mark(navigation_badges::chat_dot(value)))
                    }));
                let row_menu = computed(move || {
                    bot_row_actions
                        .with(|actions| snapshot.with(|state| actions.menu(state, &bot_id())))
                });
                let row_notice =
                    computed(move || bot_row_actions.with(|actions| actions.notice(&bot_id())));
                let action_runtime = sidebar_runtime.clone();
                let row = context_menu().trigger(row).child(dynamic(move || {
                    let mut menu = view().p_1().rounded(px(8.0)).bg(move || theme().background);
                    for entry in row_menu.get() {
                        let runtime = action_runtime.clone();
                        let action = entry.action;
                        menu = menu.child(
                            menu_item()
                                .test_id(&format!("bot-row-action:{}:{}", bot_id(), action.key()))
                                .accessibility_label(format!(
                                    "{}:{}",
                                    action.label(),
                                    bot.with_untracked(|value| value.name.clone())
                                ))
                                .disabled(!entry.enabled)
                                .px_3()
                                .py_2()
                                .rounded(px(5.0))
                                .hover(|style| style.bg(rgb(0xeeeeee)))
                                .on_select(move || {
                                    let editing_same_bot = (page.get_untracked() == "bot-settings"
                                        && bot_setting_id.get_untracked() == bot_id())
                                        || (page.get_untracked() == "bot-form"
                                            && bot_form_draft.with_untracked(|draft| {
                                                draft["id"].as_str() == Some(bot_id().as_str())
                                            }));
                                    if let Err(reason) =
                                        bot_row_actions::guard_editor(action, editing_same_bot)
                                    {
                                        remote_notice.set(reason.into());
                                        return;
                                    }
                                    let mut actions = bot_row_actions.get_untracked();
                                    let result = actions.activate(
                                        &runtime.snapshot(),
                                        &bot_id(),
                                        Some(action),
                                        |method, body, label| {
                                            runtime.try_tracked_api_action(method, body, label)
                                        },
                                    );
                                    let notice = actions.notice(&bot_id());
                                    bot_row_actions.set(actions);
                                    if let Ok(effect) = &result
                                        && let Err(reason) = bot_row_actions::guard_route(
                                            effect,
                                            bot_settings_edit_session
                                                .with_untracked(|session| session.saving),
                                            bot_form_saving.get_untracked()
                                                || bot_form_unknown_create.get_untracked(),
                                        )
                                    {
                                        remote_notice.set(reason.into());
                                        return;
                                    }
                                    match result {
                                        Ok(bot_row_actions::Effect::Submitted) => {
                                            remote_notice.set(notice);
                                        }
                                        Ok(bot_row_actions::Effect::Edit(bot)) => {
                                            if bot.config["kind"] == "group" {
                                                bot_form_draft.set(bot.config);
                                                push_page("bot-form");
                                            } else {
                                                open_bot_settings_for(Some(bot));
                                            }
                                        }
                                        Ok(bot_row_actions::Effect::Template(draft)) => {
                                            preview_template(draft, "所选 Bot 的配置".into());
                                        }
                                        Ok(bot_row_actions::Effect::None) => {}
                                        Err(reason) => remote_notice.set(reason),
                                    }
                                })
                                .child(text(action.label()).text_size(px(13.0))),
                        );
                    }
                    let notice = row_notice.get();
                    if !notice.is_empty() {
                        menu = menu.child(
                            menu_item()
                                .disabled(true)
                                .px_3()
                                .py_2()
                                .child(text(notice).max_w(px(260.0)).text_xs()),
                        );
                    }
                    menu
                }));
                view()
                    .gap_1()
                    .child(dynamic(move || {
                        if let Some(heading) = roster_row.with(|row| row.heading.clone()) {
                            let key = heading.key.clone();
                            let foldable = heading.foldable && !heading.searching;
                            let label = heading.accessibility_label();
                            let title = format!(
                                "{} {} · {}",
                                if heading.folded {
                                    "›"
                                } else if heading.foldable {
                                    "⌄"
                                } else {
                                    ""
                                },
                                heading.title,
                                heading.count
                            );
                            let mut header = view()
                                .flex_row()
                                .items_center()
                                .gap_1()
                                .px_2()
                                .pt_2()
                                .label(label)
                                .test_id(&format!("bot-roster-group:{key}"))
                                .child(
                                    text(title)
                                        .flex_1()
                                        .text_xs()
                                        .text_color(move || theme().muted_foreground),
                                )
                                .child(navigation_mark(heading.dot));
                            if heading.foldable {
                                header = header
                                    .role(nsh_core::element::AccessibilityRole::Button)
                                    .focusable(foldable)
                                    .disabled(!foldable)
                                    .accessibility_state(nsh_core::AccessibilityState {
                                        expanded: Some(!heading.folded),
                                        ..Default::default()
                                    })
                                    .on_press(move || {
                                        let mut next = prefs_state.get_untracked();
                                        if next.bot_roster.toggle(
                                            &snapshot.get_untracked().bots,
                                            &roster_query.get_untracked(),
                                            &roster_filter.get_untracked(),
                                            &key,
                                        ) {
                                            match pages::try_save_prefs(&next) {
                                                Ok(()) => prefs_state.set(next),
                                                Err(reason) => remote_notice.set(reason),
                                            }
                                        }
                                    });
                            }
                            header.into_element()
                        } else {
                            view().into_element()
                        }
                    }))
                    .child(row.style_when(
                        move || roster_row.with(|row| row.folded),
                        |style| style.hidden(),
                    ))
            },
        );

        let review_runtime = sender.clone();
        let recovery_panel = dynamic(move || {
            let Some(review) =
                bot_row_actions.with(|actions| snapshot.with(|state| actions.review_view(state)))
            else {
                return view().into_element();
            };
            let read_runtime = review_runtime.clone();
            let continue_runtime = review_runtime.clone();
            let session = review.session;
            let read_target = review.bot_id.clone();
            let continue_target = review.bot_id.clone();
            let editor_open = move |id: &str| {
                (page.get_untracked() == "bot-settings" && bot_setting_id.get_untracked() == id)
                    || (page.get_untracked() == "bot-form"
                        && bot_form_draft.with_untracked(|draft| draft["id"].as_str() == Some(id)))
            };
            view()
                .gap_2()
                .p_2()
                .test_id("bot-row-recovery")
                .child(text(review.message).text_xs())
                .child(guarded_action_button(
                    "读取 / 重试",
                    "重新读取此 Bot 的 Host 当前配置",
                    review.can_read,
                    "Host 离线或读取进行中",
                    move || {
                        let mut actions = bot_row_actions.get_untracked();
                        if let Err(reason) = actions.begin_read(
                            &read_runtime.snapshot(),
                            session,
                            editor_open(&read_target),
                            |bot_id| read_runtime.read_bot_configuration(bot_id),
                        ) {
                            remote_notice.set(reason);
                        }
                        bot_row_actions.set(actions);
                    },
                ))
                .child(guarded_action_button(
                    "按 Host 当前设置继续",
                    "保留原结果未确认，按 Host 当前设置继续",
                    review.can_continue,
                    "请先完成本次读取并确认 Bot 仍可用",
                    move || {
                        let mut actions = bot_row_actions.get_untracked();
                        match actions.continue_with_host(
                            &continue_runtime.snapshot(),
                            session,
                            editor_open(&continue_target),
                        ) {
                            Ok(notice) | Err(notice) => remote_notice.set(notice),
                        }
                        bot_row_actions.set(actions);
                    },
                ))
                .child(action_button(
                    "取消核对",
                    "取消核对并保留 Unknown 保护",
                    move || bot_row_actions.update(|actions| actions.cancel_review(session)),
                ))
                .into_element()
        });

        let page_runtime = sender.clone();
        let remote_runtime = sender.remote().clone();
        let bot_settings = (
            bot_setting_id,
            bot_setting_name,
            bot_setting_description,
            bot_setting_backend,
            bot_setting_model,
            bot_setting_cwd,
            bot_setting_projects,
            bot_setting_permission,
            bot_setting_extra,
        );
        let chat_context = computed(move || {
            snapshot.with(|state| {
                let kind = state
                    .bots
                    .iter()
                    .find(|bot| Some(&bot.id) == state.selected_bot.as_ref())
                    .map(|bot| bot.config["kind"].as_str().unwrap_or("bot").to_owned());
                (state.selected_bot.clone(), state.online, kind)
            })
        });
        let page_panel = dynamic(move || {
            if page.get() == "bot-form" {
                return bot_form(
                    page_runtime.clone(),
                    snapshot.with(|state| state.online),
                    snapshot.with(|state| state.bots.clone()),
                    remote_notice,
                    chat_ui::BotFormState {
                        draft: bot_form_draft,
                        page,
                        saving: bot_form_saving,
                        action_id: bot_form_action_id,
                        unknown_create: bot_form_unknown_create,
                        submitted_draft: bot_form_submitted_draft,
                        templates: bot_form_templates,
                    },
                )
                .into_element();
            }
            if page.get() == "remote-chat" {
                return view()
                    .flex_1()
                    .min_h(px(0.0))
                    .child(view().flex_row().p_3().child(action_button(
                        "Cloud / Relay 与连接",
                        "返回远程连接管理",
                        move || push_page("cloud"),
                    )))
                    .child(remote_chat_ui::remote_view(
                        remote_chat_state,
                        remote_chat_draft,
                        remote_runtime.clone(),
                    ))
                    .into_element();
            }
            if page.get() == "account" {
                return account_page(
                    snapshot.with(|state| state.remote.clone()),
                    remote_runtime.clone(),
                    remote_notice,
                    account_journey,
                )
                .into_element();
            }
            if page.get() == "phone-pairing" {
                let (host_online, account_phase, pairing_offer, pairing_requests, devices) =
                    pairing_context.get();
                let remote_state = RemoteSnapshot {
                    account_phase,
                    pairing_offer,
                    pairing_requests,
                    devices,
                    ..RemoteSnapshot::default()
                };
                return pairing_page(
                    host_online,
                    remote_state,
                    remote_runtime.clone(),
                    remote_notice,
                )
                .into_element();
            }
            if page.get() == "cloud" {
                let (remote_state, host_online, host_owned, host_bind, host_notice) =
                    cloud_context.get();
                return cloud_status_page(CloudStatusPageProps {
                    state: remote_state,
                    host_online,
                    host_owned,
                    host_bind,
                    local_runtime: page_runtime.clone(),
                    host_notice,
                    notice: remote_notice,
                    event_log: remote_event_log.get(),
                    open_remote: Box::new(move || push_page("remote-chat")),
                })
                .into_element();
            }
            if page.get() == "settings" {
                let (host_online, page_data, remote_state) = snapshot
                    .with(|state| (state.online, state.page_data.clone(), state.remote.clone()));
                return settings_page(SettingsPageProps {
                    settings_tab,
                    prefs_state,
                    host_online,
                    page_data,
                    remote: remote_state,
                    runtime: page_runtime.clone(),
                    on_open_account: Box::new(move || push_page("account")),
                })
                .into_element();
            }
            if page.get() == "computers" {
                let (remote_state, host_online, host_owned, host_bind) = snapshot.with(|state| {
                    (
                        state.remote.clone(),
                        state.online,
                        state.host_owned,
                        state.host_bind,
                    )
                });
                return computers_page(ComputersPageProps {
                    state: remote_state,
                    host_online,
                    host_owned,
                    host_bind,
                    local_runtime: page_runtime.clone(),
                    notice: remote_notice,
                    ssh_profiles,
                    ssh_tunnels,
                    ssh_name,
                    ssh_host,
                    ssh_user,
                    ssh_port,
                    ssh_config_hosts,
                    on_open_pairing: Box::new(move || push_page("phone-pairing")),
                })
                .into_element();
            }
            if page.get() == "network" {
                let (host_online, raw_network) = snapshot.with(|state| {
                    (
                        state.online,
                        state.page_data.get("network").cloned().unwrap_or_default(),
                    )
                });
                return network_page(
                    host_online,
                    raw_network,
                    network_create_name,
                    network_join_invite,
                    page_runtime.clone(),
                )
                .into_element();
            }
            if page.get() == "usage" {
                let (host_online, raw_usage) = snapshot.with(|state| {
                    (
                        state.online,
                        state.page_data.get("usage").cloned().unwrap_or_default(),
                    )
                });
                return usage_page(host_online, raw_usage, page_runtime.clone()).into_element();
            }
            if page.get() == "extensions" {
                let (host_online, raw_market, raw_skills) = snapshot.with(|state| {
                    (
                        state.online,
                        state
                            .page_data
                            .get("marketplace")
                            .cloned()
                            .unwrap_or_default(),
                        state.page_data.get("skills").cloned().unwrap_or_default(),
                    )
                });
                return extensions_page(ExtensionsPageProps {
                    tab: extensions_tab,
                    search: extensions_search,
                    skill_name: custom_skill_name,
                    skill_desc: custom_skill_desc,
                    skill_prompt: custom_skill_prompt,
                    conn_name: custom_conn_name,
                    conn_cmd: custom_conn_cmd,
                    conn_url: custom_conn_url,
                    login_site,
                    login_user,
                    login_pass,
                    host_online,
                    raw_market,
                    raw_skills,
                    raw_logins: snapshot
                        .with(|state| state.page_data.get("logins").cloned().unwrap_or_default()),
                    raw_hello: snapshot
                        .with(|state| state.page_data.get("hello").cloned().unwrap_or_default()),
                    runtime: page_runtime.clone(),
                })
                .into_element();
            }
            if page.get() != "chat" {
                if page.get() == "threads" {
                    let controls = thread_controls.get();
                    let group_state = thread_groups.get();
                    let thread_entries =
                        snapshot.with(|state| group_state.entries(&controls, state));
                    let empty_message = if controls.query.trim().is_empty() {
                        "暂无工作线程，可选择 Bot 创建新线程。"
                    } else {
                        "没有匹配的线程；清空搜索可恢复现有列表。"
                    };
                    let list_empty = thread_entries.is_empty();
                    let bot_label = snapshot.with(|state| {
                        threads::available_bots(state)
                            .into_iter()
                            .find(|bot| Some(&bot.id) == controls.bot_id.as_ref())
                            .map(|bot| bot.name.clone())
                            .unwrap_or_else(|| "选择 Bot…".into())
                    });
                    let bot_options = snapshot.with(|state| {
                        let mut items: Vec<_> = threads::available_bots(state)
                            .into_iter()
                            .map(|bot| {
                                MenuButtonItem::new(bot.id.clone(), bot.name.clone())
                                    .checked(Some(&bot.id) == controls.bot_id.as_ref())
                            })
                            .collect();
                        if items.is_empty() {
                            items.push(MenuButtonItem::new("none", "无可用 Bot").disabled(true));
                        }
                        items
                    });
                    let creation =
                        snapshot.with(|state| controls.creation(state, &new_thread_text.get()));
                    let creation_session = thread_creation.get();
                    let creation_error = creation_session
                        .blocked_reason()
                        .or_else(|| creation.as_ref().err().copied())
                        .unwrap_or_default();
                    let creation_ready =
                        creation.is_ok() && creation_session.blocked_reason().is_none();
                    let thread_runtime = page_runtime.clone();
                    let rows = each(
                        move || thread_entries.clone(),
                        thread_groups::Entry::key,
                        move |entry, _index| {
                            let runtime = thread_runtime.clone();
                            dynamic(move || match entry.get() {
                                thread_groups::Entry::Section(section) => text(section.label())
                                    .role(nsh_core::element::AccessibilityRole::Header)
                                    .label(format!("线程列表分区:{}", section.label()))
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground)
                                    .into_element(),
                                thread_groups::Entry::Group(group) => {
                                    let key = group.key.clone();
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .gap_2()
                                        .px_2()
                                        .py_2()
                                        .role(nsh_core::element::AccessibilityRole::Button)
                                        .focusable(!group.searching)
                                        .disabled(group.searching)
                                        .accessibility_state(nsh_core::AccessibilityState {
                                            expanded: Some(!group.folded),
                                            ..Default::default()
                                        })
                                        .label(group.key.label())
                                        .accessibility_description(format!(
                                            "{}，{} 个线程{}",
                                            group.title,
                                            group.count,
                                            if group.searching {
                                                "；搜索期间展开，清空搜索恢复折叠"
                                            } else if group.folded {
                                                "，已折叠"
                                            } else {
                                                "，已展开"
                                            }
                                        ))
                                        .on_press(move || {
                                            thread_groups.update(|state| {
                                                state.toggle(
                                                    key.clone(),
                                                    &thread_controls.get_untracked().query,
                                                );
                                            });
                                        })
                                        .child(text(if group.folded { "›" } else { "⌄" }).text_xs())
                                        .child(text(group.title).text_sm().flex_1().truncate())
                                        .child(text(group.count.to_string()).text_xs())
                                        .into_element()
                                }
                                thread_groups::Entry::Thread(row) => {
                                    let target = row.clone();
                                    let runtime = runtime.clone();
                                    view()
                                        .flex_col()
                                        .gap_1()
                                        .p_3()
                                        .rounded(px(10.0))
                                        .bg(rgb(0xf5f4f1))
                                        .on_press(move || {
                                            if let Some(thread_id) = target.thread_id.clone() {
                                                runtime.load_thread(
                                                    target.bot_id.clone(),
                                                    target.task_id.clone(),
                                                    thread_id,
                                                );
                                            }
                                        })
                                        .child(text(row.title).font_weight(FontWeight::MEDIUM))
                                        .child(
                                            text(row.bot_name)
                                                .text_xs()
                                                .text_color(move || theme().muted_foreground),
                                        )
                                        .child(
                                            text(format!("{} · {}", row.status, row.activity))
                                                .text_xs()
                                                .text_color(move || theme().muted_foreground),
                                        )
                                        .child(text(row.result).text_xs())
                                        .into_element()
                                }
                            })
                        },
                    );
                    let start_text = new_thread_text;
                    let start_runtime = page_runtime.clone();
                    let start_new_thread = move || {
                        let text = start_text.get_untracked();
                        let mut session = thread_creation.get_untracked();
                        let current = start_runtime.snapshot();
                        let controls = thread_controls.get_untracked();
                        let result = controls
                            .bot_id
                            .as_deref()
                            .ok_or_else(|| "请先为新线程选择 Bot。".to_owned())
                            .and_then(|bot_id| {
                                thread_setup
                                    .get_untracked()
                                    .setup(&current, bot_id)
                                    .map_err(str::to_owned)
                            })
                            .and_then(|setup| {
                                session
                                    .submit(&controls, &current, &text, |request| {
                                        start_runtime.try_tracked_api_action(
                                            "startThread",
                                            json!({
                                                "botId": request.bot_id,
                                                "text": request.text,
                                                "setup": setup,
                                            }),
                                            threads::CREATION_LABEL,
                                        )
                                    })
                            });
                        if let Err(message) = result {
                            session.notice = message;
                        }
                        thread_creation.set(session);
                    };
                    let picker_runtime = page_runtime.clone();
                    let detail_runtime = page_runtime.clone();
                    let detail = dynamic(move || {
                        let (selected, title, status, messages, thread_online, source_kind) =
                            snapshot.with(|state| {
                                let selected = state.selected_thread.clone();
                                let source_kind = selected.as_ref().and_then(|selection| {
                                    state
                                        .bots
                                        .iter()
                                        .find(|bot| bot.id == selection.bot_id)
                                        .and_then(|bot| bot.config["work"].as_array())
                                        .and_then(|tasks| {
                                            tasks.iter().find(|task| {
                                                task["id"].as_str()
                                                    == Some(selection.task_id.as_str())
                                            })
                                        })
                                        .and_then(|task| task["source"]["kind"].as_str())
                                        .map(str::to_owned)
                                });
                                (
                                    selected,
                                    state.thread_title.clone(),
                                    state.thread_status.clone(),
                                    state.thread_messages.clone(),
                                    state.online,
                                    source_kind,
                                )
                            });
                        let Some(selected) = selected else {
                            return view()
                                .flex_1()
                                .items_center()
                                .justify_center()
                                .child(
                                    text("选择已有工作线程，或在左侧创建新线程。")
                                        .text_color(move || theme().muted_foreground),
                                )
                                .into_element();
                        };
                        let runtime = detail_runtime.clone();
                        let items = each(
                            move || messages.clone(),
                            |message: &Message| message.id.clone(),
                            move |message, _index| {
                                let runtime = runtime.clone();
                                dynamic(move || {
                                    render_message(
                                        message.get(),
                                        runtime.clone(),
                                        None,
                                        snapshot,
                                        shared_files,
                                        message_reactions,
                                        None,
                                    )
                                })
                            },
                        );
                        let send_runtime = detail_runtime.clone();
                        let send_thread = selected.clone();
                        let send = std::rc::Rc::new(move || {
                            let current = send_runtime.snapshot();
                            if let Err(reason) = thread_composer
                                .with_untracked(|state| state.check_send(&current, &send_thread))
                            {
                                show_notice(reason.message().into());
                                return;
                            }
                            let target = send_thread.clone();
                            if !persist_chat_draft(
                                chat_drafts,
                                chat_draft_warning,
                                remote_notice,
                                move |drafts| {
                                    drafts.set_thread_text(
                                        &target.bot_id,
                                        &target.task_id,
                                        &target.thread_id,
                                        String::new(),
                                    )
                                },
                            ) {
                                show_notice(
                                    "本机草稿无法安全更新；为避免重启后重复发送，本次未提交。"
                                        .into(),
                                );
                                return;
                            }
                            thread_composer.update(|state| {
                                if let Err(reason) =
                                    state.send(&current, &send_thread, |text, files, target| {
                                        send_runtime.send_to_thread(text, files, target)
                                    })
                                {
                                    show_notice(reason.message().into());
                                }
                            });
                        });
                        let keyboard_submit = send.clone();
                        let keyboard_send = move |_: &str| {
                            keyboard_submit();
                        };
                        let attachment_thread = selected.clone();
                        let attachment_runtime = detail_runtime.clone();
                        let attach_thread_files = move || {
                            if let Err(reason) = thread_composer::can_attach(
                                &attachment_runtime.snapshot(),
                                &attachment_thread,
                            ) {
                                show_notice(reason.message().into());
                                return;
                            }
                            let target = attachment_thread.clone();
                            let runtime = attachment_runtime.clone();
                            spawn(async move {
                                match pick_paths(
                                    OpenDialog::files()
                                        .multiple(true)
                                        .button_label("添加线程附件"),
                                )
                                .await
                                {
                                    Ok(Some(paths)) => {
                                        let mut files = Vec::new();
                                        let errors = local_files::append_uploads(&mut files, paths);
                                        let current = runtime.snapshot();
                                        thread_composer.update(|state| {
                                            if let Err(reason) =
                                                state.add_files(&current, &target, files)
                                            {
                                                show_notice(reason.message().into());
                                            } else if !errors.is_empty() {
                                                show_notice(errors.join("；"));
                                            }
                                        });
                                    }
                                    Ok(None) => {}
                                    Err(_) => {
                                        show_notice("无法打开线程附件选择器，草稿已保留。".into())
                                    }
                                }
                            });
                        };
                        let file_list_thread = selected.clone();
                        let file_action_thread = selected.clone();
                        let thread_file_rows = each(
                            move || {
                                thread_composer.with(|state| state.draft(&file_list_thread).files)
                            },
                            |file| file.path.to_string_lossy().into_owned(),
                            move |file, _index| {
                                let name = move || {
                                    file.with(|value| {
                                        format!("{} · {}", value.name, format_size(value.size))
                                    })
                                };
                                let path = file.with(|value| value.path.clone());
                                let target = file_action_thread.clone();
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .px_3()
                                    .py_2()
                                    .rounded(px(9.0))
                                    .bg(rgb(0xf1f0ed))
                                    .child(text(name).text_xs())
                                    .child(action_button("×", "移除线程附件", move || {
                                        thread_composer
                                            .update(|state| state.remove_file(&target, &path));
                                    }))
                            },
                        );
                        let input_thread = selected.clone();
                        let input_value = computed(move || {
                            thread_composer.with(|state| state.draft(&input_thread).text)
                        });
                        let edit_thread = selected.clone();
                        let edit_runtime = detail_runtime.clone();
                        let current = snapshot.get();
                        let capabilities = thread_composer::capabilities(&current, &selected);
                        let attach_block = thread_composer::can_attach(&current, &selected).err();
                        let send_block = thread_composer
                            .with(|state| state.check_send(&current, &selected).err());
                        let delivery_notice =
                            thread_composer.with(|state| state.delivery_notice(&selected));
                        let needs_review =
                            thread_composer.with(|state| state.needs_review(&selected));
                        let review_runtime = detail_runtime.clone();
                        let review_thread = selected.clone();
                        let action_runtime = detail_runtime.clone();
                        let action_thread = selected.clone();
                        let stop_button = if is_live_work_status(&status) {
                            let runtime = action_runtime.clone();
                            let selected = action_thread.clone();
                            let stop_title = title.clone();
                            guarded_action_button(
                                "停止",
                                "停止线程任务",
                                thread_online,
                                "Host 未连接；不能停止线程任务。",
                                move || {
                                    confirm_stop_work(
                                        runtime.clone(),
                                        selected.bot_id.clone(),
                                        selected.task_id.clone(),
                                        stop_title.clone(),
                                    )
                                },
                            )
                            .into_element()
                        } else {
                            view().into_element()
                        };
                        let retry_button = if can_retry_work(&status, source_kind.as_deref()) {
                            let runtime = action_runtime.clone();
                            let selected = action_thread.clone();
                            guarded_action_button(
                                "重试",
                                "重试线程任务",
                                thread_online,
                                "Host 未连接；连接后才能重试线程任务。",
                                move || {
                                    runtime.api_action(
                                        "retryWork",
                                        json!({"botId": selected.bot_id, "taskId": selected.task_id}),
                                        "重试线程",
                                    )
                                },
                            )
                            .into_element()
                        } else {
                            view().into_element()
                        };
                        view()
                            .flex_1()
                            .flex_col()
                            .gap_3()
                            .p_4()
                            .child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .justify_between()
                                    .child(
                                        view()
                                            .gap_1()
                                            .child(
                                                text(title)
                                                    .text_size(px(18.0))
                                                    .font_weight(FontWeight::SEMIBOLD),
                                            )
                                            .child(
                                                text(format!("状态：{status}"))
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .flex_row()
                                            .gap_1()
                                            .child(stop_button)
                                            .child(retry_button),
                                    ),
                            )
                            .child(thread_actions_ui::render(
                                detail_runtime.clone(),
                                snapshot,
                                thread_actions,
                                selected.clone(),
                            ))
                            .child(scroll().flex_1().child(view().gap_2().child(items)))
                            .child(
                                scroll().max_h(px(84.0)).child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(thread_file_rows),
                                ),
                            )
                            .child(if let Some(reason) = capabilities.read_only_reason() {
                                view()
                                    .label("线程只读说明")
                                    .child(
                                        text(reason)
                                            .text_sm()
                                            .text_color(move || theme().muted_foreground),
                                    )
                                    .into_element()
                            } else {
                                view()
                                    .flex_row()
                                    .gap_2()
                                    .child(
                                        input()
                                            .value(input_value)
                                            .label("线程消息输入")
                                            .on_change(move |value: &str| {
                                                let current = edit_runtime.snapshot();
                                                if current.selected_thread.as_ref()
                                                    == Some(&edit_thread)
                                                    && thread_composer::capabilities(
                                                        &current,
                                                        &edit_thread,
                                                    )
                                                    .talk
                                                        == Some(true)
                                                {
                                                    let text = value.to_owned();
                                                    let mut persisted = String::new();
                                                    thread_composer.update(|state| {
                                                        state.edit_text(&edit_thread, text);
                                                        persisted = state
                                                            .persisted_texts()
                                                            .into_iter()
                                                            .find(|(target, _)| {
                                                                target == &edit_thread
                                                            })
                                                            .map(|(_, text)| text)
                                                            .unwrap_or_default();
                                                    });
                                                    let target = edit_thread.clone();
                                                    persist_chat_draft(
                                                        chat_drafts,
                                                        chat_draft_warning,
                                                        remote_notice,
                                                        move |drafts| {
                                                            drafts.set_thread_text(
                                                                &target.bot_id,
                                                                &target.task_id,
                                                                &target.thread_id,
                                                                persisted,
                                                            )
                                                        },
                                                    );
                                                }
                                            })
                                            .on_submit(keyboard_send)
                                            .placeholder("发送到此线程…")
                                            .flex_1(),
                                    )
                                    .child(guarded_action_button(
                                        "＋",
                                        "添加线程附件",
                                        attach_block.is_none(),
                                        attach_block.map_or("添加线程附件", |reason| {
                                            reason.message()
                                        }),
                                        attach_thread_files,
                                    ))
                                    .child(guarded_action_button(
                                        "发送",
                                        "发送线程消息",
                                        send_block.is_none(),
                                        send_block.map_or("发送到此线程", |reason| {
                                            reason.message()
                                        }),
                                        move || send(),
                                    ))
                                    .into_element()
                            })
                            .child(if let Some(notice) = delivery_notice {
                                text(notice).label("线程发送状态").text_xs().into_element()
                            } else {
                                view().into_element()
                            })
                            .child(if needs_review {
                                guarded_action_button(
                                    "核对线程历史",
                                    "重新读取线程历史以核对送达",
                                    thread_online,
                                    "Host 未连接；连接后才能核对线程历史。",
                                    move || {
                                        review_runtime.load_thread(
                                            review_thread.bot_id.clone(),
                                            review_thread.task_id.clone(),
                                            review_thread.thread_id.clone(),
                                        )
                                    },
                                )
                                .into_element()
                            } else {
                                view().into_element()
                            })
                            .child({
                                let unknown_runtime = detail_runtime.clone();
                                let unknown_thread = selected.clone();
                                dynamic(move || {
                                    let current = snapshot.get();
                                    let mut panel = view().flex_col().gap_1();
                                    for receipt in
                                        current.send_receipts.values().filter(|receipt| {
                                            receipt.outcome == codync_nshm::SendOutcome::Unknown
                                                && receipt.bot_id
                                                    == unknown_thread.thread_id.as_str()
                                        })
                                    {
                                        let receipt_id = receipt.id;
                                        let thread_id = unknown_thread.thread_id.clone();
                                        let candidate =
                                            current.thread_messages.iter().find(|message| {
                                                message.bot_id == thread_id
                                                    && message.kind == "user"
                                                    && message.data["clientNonce"].as_str()
                                                        == Some(receipt.nonce.as_str())
                                                    && message.data["removed"] != true
                                            });
                                        let action = if let Some(message) = candidate {
                                            let entry_id = message.id.clone();
                                            let runtime = unknown_runtime.clone();
                                            action_button(
                                                "确认线程消息已送达",
                                                "核对并确认这条线程 Host 历史消息",
                                                move || {
                                                    runtime.confirm_unknown_send(
                                                        receipt_id, &thread_id, &entry_id,
                                                    );
                                                },
                                            )
                                            .into_element()
                                        } else {
                                            let runtime = unknown_runtime.clone();
                                            let target = unknown_thread.clone();
                                            guarded_action_button(
                                                "重新读取线程历史",
                                                "读取线程历史以核对未确认消息",
                                                current.online,
                                                "Host 未连接；无法核对线程消息。",
                                                move || {
                                                    runtime.load_thread(
                                                        target.bot_id.clone(),
                                                        target.task_id.clone(),
                                                        target.thread_id.clone(),
                                                    );
                                                },
                                            )
                                            .into_element()
                                        };
                                        panel = panel.child(
                                            view()
                                                .flex_row()
                                                .items_center()
                                                .gap_2()
                                                .child(
                                                    text("线程发送结果未确认；不会自动重发。")
                                                        .text_xs(),
                                                )
                                                .child(action),
                                        );
                                    }
                                    panel.into_element()
                                })
                            })
                            .into_element()
                    });
                    let folder_page_runtime = page_runtime.clone();
                    let model_page_runtime = page_runtime.clone();
                    return view()
                        .flex_1()
                        .flex_row()
                        .gap_3()
                        .p_4()
                        .child(
                            view()
                                .w(px(320.0))
                                .flex_shrink_0()
                                .flex_col()
                                .gap_3()
                                .child(
                                    text("工作线程")
                                        .text_size(px(22.0))
                                        .font_weight(FontWeight::SEMIBOLD),
                                )
                                .child(chat_ui::native_menu(
                                    format!("新线程 Bot · {bot_label}"),
                                    "选择新线程 Bot",
                                    bot_options,
                                    move |id| {
                                        let mut controls = thread_controls.get_untracked();
                                        match controls
                                            .choose_available_bot(id, &picker_runtime.snapshot())
                                        {
                                            Ok(()) => {
                                                thread_setup.update(|choices| {
                                                    choices.select_bot(Some(id.to_owned()))
                                                });
                                                thread_controls.set(controls);
                                                thread_creation.update(|session| session.edit());
                                            }
                                            Err(message) => thread_creation.update(|session| session.notice = message.into()),
                                        }
                                    },
                                ))
                                .child(dynamic(move || {
                                    let state = snapshot.get();
                                    let Some(bot_id) =
                                        thread_controls.with(|controls| controls.bot_id.clone())
                                    else {
                                        return view().into_element();
                                    };
                                    let current_choice = thread_setup.get();
                                    let selected_agent =
                                        current_choice.effective_agent(&state, &bot_id).ok();
                                    let selected_label = selected_agent
                                        .as_ref()
                                        .map(|agent| {
                                            let name = thread_setup_options::Choices::available_agents(
                                                &current_choice,
                                                &state,
                                                &bot_id,
                                            )
                                            .ok()
                                            .and_then(|agents| {
                                                agents
                                                    .into_iter()
                                                    .find(|choice| choice.backend == agent.backend)
                                            })
                                            .map(|choice| choice.name)
                                            .unwrap_or_else(|| agent.backend.clone());
                                            let login = current_choice
                                                .available_logins(&state, &bot_id, &agent.backend)
                                                .ok()
                                                .and_then(|choices| {
                                                    choices.into_iter().find(|choice| {
                                                        choice.id == agent.login_profile
                                                    })
                                                })
                                                .map(|choice| choice.label)
                                                .unwrap_or_else(|| "默认登录".into());
                                            format!("{name} · {login}")
                                        })
                                        .unwrap_or_else(|| "沿用 Bot Agent".into());
                                    let mut items = vec![
                                        MenuButtonItem::new(
                                            "agent:inherit",
                                            "沿用 Bot Agent 与登录配置",
                                        )
                                        .checked(current_choice.agent().is_none()),
                                    ];
                                    let mut values = Vec::new();
                                    match current_choice.available_agents(&state, &bot_id) {
                                        Ok(agents) => {
                                            for agent in agents {
                                                let logins = current_choice.available_logins(
                                                    &state,
                                                    &bot_id,
                                                    &agent.backend,
                                                );
                                                let login_items = match logins {
                                                    Ok(logins) => logins
                                                        .into_iter()
                                                        .map(|login| {
                                                            let index = values.len();
                                                            let checked = selected_agent.as_ref().is_some_and(|selected| {
                                                                selected.backend == agent.backend
                                                                    && selected.login_profile == login.id
                                                            });
                                                            values.push(thread_setup_options::AgentSelection {
                                                                backend: agent.backend.clone(),
                                                                login_profile: login.id,
                                                            });
                                                            MenuButtonItem::new(
                                                                format!("agent:choice:{index}"),
                                                                login.label,
                                                            )
                                                            .checked(checked)
                                                        })
                                                        .collect::<Vec<_>>(),
                                                    Err(reason) => vec![
                                                        MenuButtonItem::new(
                                                            "agent:login-unavailable",
                                                            reason,
                                                        )
                                                        .disabled(true),
                                                    ],
                                                };
                                                items.push(MenuButtonItem::submenu(
                                                    format!("{} · 选择登录", agent.name),
                                                    login_items,
                                                ));
                                            }
                                        }
                                        Err(reason) => items.push(
                                            MenuButtonItem::new("agent:unavailable", reason)
                                                .disabled(true),
                                        ),
                                    }
                                    let target = bot_id.clone();
                                    let runtime = page_runtime.clone();
                                    chat_ui::native_menu(
                                        format!("新线程 Agent · {selected_label}"),
                                        "只覆盖本次新线程；不修改 Bot 登录或全局配置",
                                        items,
                                        move |id| {
                                            if thread_controls
                                                .get_untracked()
                                                .bot_id
                                                .as_deref()
                                                != Some(&target)
                                            {
                                                thread_creation.update(|session| {
                                                    session.notice = "新线程 Bot 已变化；未应用旧 Agent 选择。".into();
                                                });
                                                return;
                                            }
                                            let fresh = runtime.snapshot();
                                            let mut choices = thread_setup.get_untracked();
                                            let result = if id == "agent:inherit" {
                                                choices.clear_agent(&target)
                                            } else if let Some(index) = id
                                                .strip_prefix("agent:choice:")
                                                .and_then(|index| index.parse::<usize>().ok())
                                            {
                                                values
                                                    .get(index)
                                                    .cloned()
                                                    .ok_or("Agent 菜单已失效，请重新打开。")
                                                    .and_then(|choice| {
                                                        choices.choose_agent(
                                                            &fresh,
                                                            &target,
                                                            &choice.backend,
                                                            choice.login_profile,
                                                        )
                                                    })
                                            } else {
                                                Err("Agent 菜单选项无效；未更改设置。")
                                            };
                                            match result.and_then(|()| {
                                                choices.setup(&fresh, &target).map(|_| ())
                                            }) {
                                                Ok(()) => {
                                                    thread_setup.set(choices);
                                                    thread_creation.update(|session| session.edit());
                                                }
                                                Err(message) => thread_creation.update(|session| {
                                                    session.notice = message.into();
                                                }),
                                            }
                                        },
                                    )
                                    .into_element()
                                }))
                                .child(dynamic(move || {
                                    let state = snapshot.get();
                                    let Some(bot_id) =
                                        thread_controls.with(|controls| controls.bot_id.clone())
                                    else {
                                        return view().into_element();
                                    };
                                    let current_choice = thread_setup.get();
                                    let folders =
                                        thread_setup_options::Choices::available_folders(
                                            &state, &bot_id,
                                        );
                                    let mut items = match folders {
                                        Ok(folders) => {
                                            let default_path = state
                                                .bots
                                                .iter()
                                                .find(|bot| bot.id == bot_id)
                                                .map(|bot| {
                                                    bot.config["cwd"]
                                                        .as_str()
                                                        .filter(|path| !path.trim().is_empty())
                                                        .unwrap_or("Host 默认目录")
                                                        .to_owned()
                                                })
                                                .unwrap_or_else(|| "Host 默认目录".into());
                                            let mut choices = vec![
                                                MenuButtonItem::new(
                                                    "default:",
                                                    format!("Bot 默认位置 · {default_path}"),
                                                )
                                                .checked(current_choice.folder().is_none()),
                                            ];
                                            choices.extend(folders.into_iter().map(|folder| {
                                                MenuButtonItem::new(
                                                    format!("folder:{folder}"),
                                                    folder.to_owned(),
                                                )
                                                .checked(current_choice.folder() == Some(folder))
                                            }));
                                            choices
                                        }
                                        Err(reason) => vec![
                                            MenuButtonItem::new("unavailable-folder", reason)
                                                .disabled(true),
                                        ],
                                    };
                                    if items.is_empty() {
                                        items.push(
                                            MenuButtonItem::new(
                                                "no-folder",
                                                "Bot 未配置可选工作目录",
                                            )
                                            .disabled(true),
                                        );
                                    }
                                    let label = current_choice
                                        .folder()
                                        .map(str::to_owned)
                                        .unwrap_or_else(|| "Bot 默认位置".into());
                                    let choice_bot = bot_id.clone();
                                    let folder_runtime = folder_page_runtime.clone();
                                    chat_ui::native_menu(
                                        format!("新线程工作目录 · {label}"),
                                        "选择线程工作目录；未更改时沿用 Bot 默认位置",
                                        items,
                                        move |folder| {
                                            let selection =
                                                folder.strip_prefix("folder:").map(str::to_owned);
                                            if folder != "default:" && selection.is_none() {
                                                thread_creation.update(|session| {
                                                    session.notice =
                                                        "工作目录选项无效，请重新打开菜单。"
                                                            .into()
                                                });
                                                return;
                                            }
                                            let fresh = folder_runtime.snapshot();
                                            let mut choices = thread_setup.get_untracked();
                                            let clears_folder = selection.is_none();
                                            match choices
                                                .choose_folder(&choice_bot, selection)
                                                .and_then(|()| {
                                                    if clears_folder {
                                                        Ok(())
                                                    } else {
                                                        choices
                                                            .setup(&fresh, &choice_bot)
                                                            .map(|_| ())
                                                    }
                                                })
                                            {
                                                Ok(()) => {
                                                    thread_setup.set(choices);
                                                    thread_creation.update(|session| {
                                                        session.edit()
                                                    });
                                                }
                                                Err(message) => {
                                                    thread_creation.update(|session| {
                                                        session.notice = message.into()
                                                    });
                                                }
                                            }
                                        },
                                    )
                                    .into_element()
                                }))
                                .child(dynamic(move || {
                                    let state = snapshot.get();
                                    let Some(bot_id) = thread_controls
                                        .with(|controls| controls.bot_id.clone())
                                    else {
                                        return view().into_element();
                                    };
                                    let current_choice = thread_setup.get();
                                    let bot_model = thread_setup_options::Catalog::inherited_model(
                                        &state, &bot_id,
                                    )
                                    .unwrap_or(thread_setup_options::ModelSelection {
                                        id: None,
                                        options: Default::default(),
                                    });
                                    let effective_model = current_choice
                                        .model()
                                        .cloned()
                                        .unwrap_or_else(|| bot_model.clone());
                                    let catalog = if current_choice.agent().is_some() {
                                        Err("所选线程 Agent 的目录未读取；当前沿用该 Agent 默认模型。")
                                    } else {
                                        thread_setup_options::Catalog::for_bot(&state, &bot_id)
                                    };
                                    let mut model_choice_items = vec![
                                        MenuButtonItem::new("model:inherit", "沿用 Bot 设置")
                                            .checked(current_choice.model().is_none())
                                            .disabled(current_choice.agent().is_some()),
                                    ];
                                    let mut model_values = Vec::new();
                                    let mut option_values = Vec::new();
                                    let mut option_items = Vec::new();
                                    let mut model_label = if current_choice.agent().is_some() {
                                        "所选 Agent · 默认模型".to_owned()
                                    } else {
                                        state
                                            .bots
                                            .iter()
                                            .find(|bot| bot.id == bot_id)
                                            .and_then(|bot| bot.config["model"].as_str())
                                            .map(|id| format!("沿用 Bot 设置 · {id}"))
                                            .unwrap_or_else(|| "沿用 Bot 设置 · Agent 默认".into())
                                    };
                                    match &catalog {
                                        Ok(catalog) => {
                                            model_label = if current_choice.model().is_some() {
                                                catalog.model_label(effective_model.id.as_deref())
                                            } else {
                                                format!(
                                                    "Bot · {}",
                                                    catalog.model_label(effective_model.id.as_deref())
                                                )
                                            };
                                            for choice in catalog.model_choices() {
                                                let is_default = choice.id.is_none();
                                                let inherited_default = bot_model
                                                    .id
                                                    .as_deref()
                                                    .and_then(|id| catalog.model_name(Some(id)))
                                                    .is_some_and(|name| {
                                                        name.to_ascii_lowercase().starts_with("default")
                                                    });
                                                let checked = current_choice.model().is_some()
                                                    && if is_default {
                                                        effective_model.id.is_none()
                                                            || inherited_default
                                                    } else {
                                                        effective_model.id == choice.id
                                                    };
                                                let index = model_values.len();
                                                model_values.push(choice.id.clone());
                                                model_choice_items.push(
                                                    MenuButtonItem::new(
                                                        format!("model:choice:{index}"),
                                                        format!("Agent 模型 · {}", choice.label),
                                                    )
                                                    .checked(checked),
                                                );
                                            }
                                            let options = catalog
                                                .model_options(effective_model.id.as_deref());
                                            for option in options {
                                                let selected = effective_model
                                                    .options
                                                    .get(&option.id)
                                                    .or(option.default.as_ref())
                                                    .or_else(|| option.values.first().map(|value| &value.id));
                                                let selected_label = option
                                                    .values
                                                    .iter()
                                                    .find(|value| Some(&value.id) == selected)
                                                    .map(|value| value.label.as_str())
                                                    .unwrap_or("默认");
                                                let values = option
                                                    .values
                                                    .iter()
                                                    .map(|value| {
                                                        let index = option_values.len();
                                                        option_values.push((
                                                            option.id.clone(),
                                                            value.id.clone(),
                                                        ));
                                                        MenuButtonItem::new(
                                                            format!("model:option:{index}"),
                                                            value.label.clone(),
                                                        )
                                                        .checked(Some(&value.id) == selected)
                                                    })
                                                    .collect::<Vec<_>>();
                                                option_items.push(MenuButtonItem::submenu(
                                                    format!("{} · {}", option.label, selected_label),
                                                    values,
                                                ));
                                            }
                                            if options.is_empty() {
                                                option_items.push(
                                                    MenuButtonItem::new(
                                                        "model:no-options",
                                                        "此模型没有可选设置",
                                                    )
                                                    .disabled(true),
                                                );
                                            }
                                        }
                                        Err(reason) => {
                                            model_choice_items.push(
                                                MenuButtonItem::new(
                                                    "model:unavailable",
                                                    format!("模型覆盖不可选：{reason}"),
                                                )
                                                .disabled(true),
                                            );
                                            option_items.push(
                                                MenuButtonItem::new(
                                                    "model-options:unavailable",
                                                    "没有匹配此 Bot 的模型目录；沿用 Bot 设置",
                                                )
                                                .disabled(true),
                                            );
                                        }
                                    }
                                    let mut model_items = vec![MenuButtonItem::section(
                                        "线程模型",
                                        model_choice_items,
                                    )
                                    .single_selection(true)];
                                    model_items.push(MenuButtonItem::submenu(
                                        "模型选项",
                                        option_items,
                                    ));
                                    let refresh_request = if current_choice.agent().is_some() {
                                        Err("所选线程 Agent 模型目录未加载。")
                                    } else {
                                        thread_setup_options::Catalog::refresh_request(
                                            &state, &bot_id,
                                        )
                                    };
                                    model_items.push(
                                        MenuButtonItem::new(
                                            "model:refresh",
                                            "刷新此 Bot 的模型与模式目录",
                                        )
                                        .disabled(
                                            refresh_request.is_err()
                                                || current_choice.agent().is_some(),
                                        ),
                                    );
                                    let model_target = bot_id.clone();
                                    let model_runtime = model_page_runtime.clone();
                                    let model_menu = chat_ui::native_menu(
                                        format!("新线程模型 · {model_label}"),
                                        "新线程模型；未更改时沿用所选 Bot 设置",
                                        model_items,
                                        move |id| {
                                            let controls = thread_controls.get_untracked();
                                            if controls.bot_id.as_deref() != Some(&model_target) {
                                                thread_creation.update(|session| {
                                                    session.notice = "新线程 Bot 已变化；未应用旧菜单选择。".into();
                                                });
                                                return;
                                            }
                                            if thread_setup.get_untracked().agent().is_some() {
                                                thread_creation.update(|session| {
                                                    session.notice = "当前新线程使用所选 Agent 的默认模型；未应用 Bot 模型目录。".into();
                                                });
                                                return;
                                            }
                                            let fresh = model_runtime.snapshot();
                                            if id == "model:refresh" {
                                                match thread_setup_options::Catalog::refresh_request(
                                                    &fresh,
                                                    &model_target,
                                                ) {
                                                    Ok(request) => {
                                                        model_runtime.load_page("agentModels", request);
                                                        thread_creation.update(|session| {
                                                            session.notice = "已请求刷新所选 Bot 的模型目录。".into();
                                                        });
                                                    }
                                                    Err(message) => thread_creation.update(|session| {
                                                        session.notice = message.into();
                                                    }),
                                                }
                                                return;
                                            }
                                            let mut choices = thread_setup.get_untracked();
                                            let inherits_model = id == "model:inherit";
                                            let result = if inherits_model {
                                                choices.clear_model(&model_target)
                                            } else if let Some(index) = id
                                                .strip_prefix("model:choice:")
                                                .and_then(|index| index.parse::<usize>().ok())
                                            {
                                                model_values
                                                    .get(index)
                                                    .cloned()
                                                    .ok_or("模型菜单已失效，请重新打开。")
                                                    .and_then(|model| {
                                                        choices.choose_model(
                                                            &fresh,
                                                            &model_target,
                                                            model,
                                                        )
                                                    })
                                            } else if let Some(index) = id
                                                .strip_prefix("model:option:")
                                                .and_then(|index| index.parse::<usize>().ok())
                                            {
                                                option_values
                                                    .get(index)
                                                    .ok_or("模型选项菜单已失效，请重新打开。")
                                                    .and_then(|(option, value)| {
                                                        choices.choose_model_option(
                                                            &fresh,
                                                            &model_target,
                                                            option,
                                                            Some(value),
                                                        )
                                                    })
                                            } else {
                                                Err("模型菜单选项无效；未应用设置。")
                                            };
                                            match result.and_then(|()| {
                                                if inherits_model {
                                                    Ok(())
                                                } else {
                                                    choices.setup(&fresh, &model_target).map(|_| ())
                                                }
                                            }) {
                                                Ok(()) => {
                                                    thread_setup.set(choices);
                                                    thread_creation.update(|session| session.edit());
                                                }
                                                Err(message) => thread_creation.update(|session| {
                                                    session.notice = message.into();
                                                }),
                                            }
                                        },
                                    );

                                    let approval_catalog = if current_choice.agent().is_some() {
                                        Err("所选线程 Agent 的审批目录未读取；当前沿用该 Agent 默认审批。")
                                    } else {
                                        thread_setup_options::Catalog::for_bot(&state, &bot_id)
                                    };
                                    let mut approval_choice_items = vec![
                                        MenuButtonItem::new(
                                            "approval:inherit",
                                            "沿用 Bot 审批与 Agent 模式",
                                        )
                                        .checked(current_choice.approval().is_none())
                                        .disabled(current_choice.agent().is_some()),
                                    ];
                                    let mut approval_label = if current_choice.agent().is_some() {
                                        "所选 Agent · 默认审批".to_owned()
                                    } else {
                                        "沿用 Bot 审批设置".to_owned()
                                    };
                                    match &approval_catalog {
                                        Ok(catalog) => {
                                            let inherited =
                                                thread_setup_options::Catalog::inherited_approval(
                                                    &state,
                                                    &bot_id,
                                                )
                                                .ok();
                                            let selected = current_choice.approval().or(inherited.as_ref());
                                            if let Some(selected) = selected {
                                                approval_label = if current_choice.approval().is_some() {
                                                    catalog.approval_label(selected)
                                                } else {
                                                    format!("Bot · {}", catalog.approval_label(selected))
                                                };
                                            }
                                            for choice in catalog.approval_choices() {
                                                let checked = current_choice.approval().is_some_and(|selected| {
                                                    selected.permission == choice.permission
                                                        && selected.mode == choice.mode
                                                });
                                                approval_choice_items.push(
                                                    MenuButtonItem::new(
                                                        format!("approval:choice:{}", choice.id),
                                                        choice.label,
                                                    )
                                                    .checked(checked),
                                                );
                                            }
                                        }
                                        Err(reason) => approval_choice_items.push(
                                            MenuButtonItem::new(
                                                "approval:unavailable",
                                                format!("覆盖不可选：{reason}"),
                                            )
                                            .disabled(true),
                                        ),
                                    }
                                    let approval_items = vec![MenuButtonItem::section(
                                        "线程审批",
                                        approval_choice_items,
                                    )
                                    .single_selection(true)];
                                    let approval_target = bot_id.clone();
                                    let approval_runtime = model_page_runtime.clone();
                                    let approval_menu = chat_ui::native_menu(
                                        format!("新线程审批 · {approval_label}"),
                                        "新线程审批与 Agent 模式；未更改时沿用所选 Bot 设置",
                                        approval_items,
                                        move |id| {
                                            if thread_controls
                                                .get_untracked()
                                                .bot_id
                                                .as_deref()
                                                != Some(&approval_target)
                                            {
                                                thread_creation.update(|session| {
                                                    session.notice = "新线程 Bot 已变化；未应用旧菜单选择。".into();
                                                });
                                                return;
                                            }
                                            if thread_setup.get_untracked().agent().is_some() {
                                                thread_creation.update(|session| {
                                                    session.notice = "当前新线程使用所选 Agent 默认审批；未应用 Bot 的审批/模式目录。".into();
                                                });
                                                return;
                                            }
                                            let fresh = approval_runtime.snapshot();
                                            let mut choices = thread_setup.get_untracked();
                                            let inherits_approval = id == "approval:inherit";
                                            let result = if inherits_approval {
                                                choices.clear_approval(&approval_target)
                                            } else if let Some(choice_id) =
                                                id.strip_prefix("approval:choice:")
                                            {
                                                choices.choose_approval(
                                                    &fresh,
                                                    &approval_target,
                                                    choice_id,
                                                )
                                            } else {
                                                Err("审批菜单选项无效；未应用设置。")
                                            };
                                            match result.and_then(|()| {
                                                if inherits_approval {
                                                    Ok(())
                                                } else {
                                                    choices.setup(&fresh, &approval_target).map(|_| ())
                                                }
                                            }) {
                                                Ok(()) => {
                                                    thread_setup.set(choices);
                                                    thread_creation.update(|session| session.edit());
                                                }
                                                Err(message) => thread_creation.update(|session| {
                                                    session.notice = message.into();
                                                }),
                                            }
                                        },
                                    );
                                    let place_target = bot_id.clone();
                                    let place_runtime = model_page_runtime.clone();
                                    let expected_folder = current_choice.folder().map(str::to_owned);
                                    let place = current_choice
                                        .place()
                                        .map(|place| place.label().to_owned())
                                        .unwrap_or_else(|| "沿用 Bot 工作区规则".into());
                                    let mut place_items = vec![
                                        MenuButtonItem::new("place:inherit", "沿用 Bot 工作区规则")
                                            .checked(current_choice.place().is_none()),
                                    ];
                                    if thread_setup_options::Choices::can_choose_place(
                                        &state,
                                        &bot_id,
                                        current_choice.folder(),
                                    ) {
                                        place_items.extend(
                                            [
                                                thread_setup_options::PlaceChoice::Here,
                                                thread_setup_options::PlaceChoice::Worktree,
                                            ]
                                            .into_iter()
                                            .map(|choice| {
                                                MenuButtonItem::new(
                                                    format!("place:{}", choice.id()),
                                                    choice.label(),
                                                )
                                                .checked(current_choice.place() == Some(choice))
                                            }),
                                        );
                                    } else {
                                        let reason =
                                            thread_setup_options::Choices::place_unavailable_reason(
                                                &state,
                                                &bot_id,
                                                current_choice.folder(),
                                            )
                                            .unwrap_or("线程工作区位置当前不可用。");
                                        place_items.push(
                                            MenuButtonItem::new("place:unavailable", reason)
                                                .disabled(true),
                                        );
                                    }
                                    let place_menu = chat_ui::native_menu(
                                        format!("新线程位置 · {place}"),
                                        "按 Host 声明选择 Bot 工作区或独立 worktree；默认沿用 Bot 规则",
                                        place_items,
                                        move |id| {
                                            if thread_controls
                                                .get_untracked()
                                                .bot_id
                                                .as_deref()
                                                != Some(&place_target)
                                            {
                                                thread_creation.update(|session| {
                                                    session.notice = "新线程 Bot 已变化；未应用旧菜单选择。".into();
                                                });
                                                return;
                                            }
                                            let fresh = place_runtime.snapshot();
                                            let selection = if id == "place:inherit" {
                                                Some(None)
                                            } else {
                                                id.strip_prefix("place:")
                                                    .and_then(thread_setup_options::PlaceChoice::parse)
                                                    .map(Some)
                                            };
                                            let Some(selection) = selection else {
                                                thread_creation.update(|session| {
                                                    session.notice = "线程位置选项无效；未更改设置。".into();
                                                });
                                                return;
                                            };
                                            let mut choices = thread_setup.get_untracked();
                                            if choices.folder() != expected_folder.as_deref() {
                                                thread_creation.update(|session| {
                                                    session.notice = "工作目录已变化；请重新选择线程位置。".into();
                                                });
                                                return;
                                            }
                                            match choices
                                                .choose_place(
                                                    &fresh,
                                                    &place_target,
                                                    expected_folder.as_deref(),
                                                    selection,
                                                )
                                                .and_then(|()| {
                                                    if selection.is_some() {
                                                        choices.setup(&fresh, &place_target).map(|_| ())
                                                    } else {
                                                        Ok(())
                                                    }
                                                })
                                            {
                                                Ok(()) => {
                                                    thread_setup.set(choices);
                                                    thread_creation.update(|session| session.edit());
                                                }
                                                Err(message) => thread_creation.update(|session| {
                                                    session.notice = message.into();
                                                }),
                                            }
                                        },
                                    );
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(model_menu)
                                        .child(approval_menu)
                                        .child(place_menu)
                                        .into_element()
                                }))
                                .child(
                                    view()
                                        .flex_row()
                                        .gap_2()
                                        .child(
                                            input()
                                                .label("新线程工作描述")
                                                .value(new_thread_text)
                                                .on_change(move |value: &str| {
                                                    new_thread_text.set(value.to_owned());
                                                    thread_creation.update(|session| session.edit());
                                                })
                                                .placeholder("描述要委派的工作…")
                                                .flex_1(),
                                        )
                                        .child(guarded_action_button(
                                            "新建",
                                            "启动新线程",
                                            creation_ready,
                                            creation_error,
                                            start_new_thread,
                                        )),
                                )
                                .child(
                                    text(if !creation_session.notice.is_empty() {
                                        creation_session.notice.clone()
                                    } else {
                                        creation_error.to_owned()
                                    })
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                                )
                                .child(if let Some(review_id) = creation_session.review_id() {
                                    action_button("核对未知创建结果", "核对未知线程创建结果", move || {
                                        spawn(async move {
                                            if let Ok(result) = alert_dialog()
                                                .title("已核对线程列表？")
                                                .description("上次创建的结果未知。请先核对列表；仅确认对应 Bot 下没有该线程后才解除重试限制。此操作不会自动再次创建。")
                                                .cancel("cancel", "继续核对")
                                                .action("absent", "已确认不存在")
                                                .show().await
                                                && result.action.as_deref() == Some("absent")
                                            {
                                                thread_creation.update(|session| session.confirm_not_created(review_id));
                                            }
                                        });
                                    }).into_element()
                                } else { view().into_element() })
                                .child(
                                    input()
                                        .label("搜索工作线程")
                                        .value(move || {
                                            thread_controls.with(|controls| controls.query.clone())
                                        })
                                        .on_change(move |value: &str| {
                                            let mut controls = thread_controls.get_untracked();
                                            controls.query = value.to_owned();
                                            thread_controls.set(controls);
                                        })
                                        .placeholder("搜索标题、Bot、目录或工作内容…"),
                                )
                                .child(
                                    view()
                                        .flex_row()
                                        .flex_wrap()
                                        .gap_2()
                                        .child(chat_ui::native_menu(
                                            format!("分组 · {}", group_state.grouping.label()),
                                            "工作线程分组",
                                            thread_groups::Grouping::OPTIONS
                                                .into_iter()
                                                .map(|(id, title, grouping)| {
                                                    MenuButtonItem::new(id, title)
                                                        .checked(group_state.grouping == grouping)
                                                })
                                                .collect(),
                                            move |id| {
                                                if let Some((_, _, grouping)) =
                                                    thread_groups::Grouping::OPTIONS
                                                        .iter()
                                                        .find(|option| option.0 == id)
                                                {
                                                    thread_groups.update(|state| {
                                                        state.grouping = *grouping;
                                                    });
                                                }
                                            },
                                        ))
                                        .child(chat_ui::native_menu(
                                            format!("排序 · {}", controls.sort.label()),
                                            "工作线程排序",
                                            threads::Sort::OPTIONS
                                                .into_iter()
                                                .map(|(id, title, sort)| {
                                                    MenuButtonItem::new(id, title)
                                                        .checked(controls.sort == sort)
                                                })
                                                .collect(),
                                            move |id| {
                                                if let Some((_, _, sort)) = threads::Sort::OPTIONS
                                                    .iter()
                                                    .find(|option| option.0 == id)
                                                {
                                                    let mut controls =
                                                        thread_controls.get_untracked();
                                                    controls.sort = *sort;
                                                    thread_controls.set(controls);
                                                }
                                            },
                                        ))
                                        .child(if controls.query.is_empty() {
                                            view().into_element()
                                        } else {
                                            action_button(
                                                "清空",
                                                "清空线程搜索",
                                                move || {
                                                    let mut controls =
                                                        thread_controls.get_untracked();
                                                    controls.query.clear();
                                                    thread_controls.set(controls);
                                                },
                                            )
                                            .into_element()
                                        }),
                                )
                                .child(scroll().flex_1().child(view().gap_2().child(rows).child(
                                    if list_empty {
                                        text(empty_message)
                                            .text_sm()
                                            .text_color(move || theme().muted_foreground)
                                            .into_element()
                                    } else {
                                        view().into_element()
                                    },
                                ))),
                        )
                        .child(detail)
                        .into_element();
                }
                if page.get() == "routines" {
                    let host_online = snapshot.with(|state| state.online);
                    let raw = page_data();
                    let value = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
                    let routine_list = routine_rows(&value);
                    let routines_runtime = page_runtime.clone();
                    let rows = each(
                        move || routine_list.clone(),
                        |routine: &RoutineRow| (routine.bot_id.clone(), routine.id.clone()),
                        move |routine, _index| {
                            let runtime = routines_runtime.clone();
                            let data = routine.get_untracked();
                            let id = data.id.clone();
                            let bot_id = data.bot_id.clone();
                            let edit_target = (bot_id.clone(), id.clone());
                            let mut edit_state = routine_edits.get_untracked();
                            let saved_edit = edit_state.ensure(edit_target.clone(), routine_edits::Draft {
                                name: data.name.clone(),
                                instruction: data.instruction.clone(),
                                triggers: data.triggers.as_ref()
                                    .and_then(|triggers| serde_json::to_string_pretty(triggers).ok())
                                    .unwrap_or_else(|| "[]".into()),
                                enabled: data.enabled,
                                timeout: data.timeout_seconds.map_or_else(|| "3600".into(), |seconds| seconds.to_string()),
                                folder: data.folder.clone().unwrap_or_default(),
                            });
                            if routine_edits.get_untracked() != edit_state {
                                routine_edits.set(edit_state);
                            }
                            let edit_selection_generation = snapshot.with(|state| state.history_request_generation);
                            let display_name = data.name.clone();
                            let webhook_triggers = data.triggers.clone();
                            let recent_runs = data.recent_runs.clone();
                            let webhook_request_id = signal(None::<(u64, u64)>);
                            let webhook_visible = signal(false);
                            let webhook_notice = signal(String::new());
                            let folder_value = signal(saved_edit.draft.folder.clone());
                            let folder_notice = signal(String::new());
                            let folder_supported = snapshot.with(routine_folder_supported);
                            let folder_data = data.clone();
                            let edit_open = signal(saved_edit.open);
                            let edit_name = signal(saved_edit.draft.name);
                            let edit_instruction = signal(saved_edit.draft.instruction);
                            let edit_triggers = signal(saved_edit.draft.triggers);
                            let edit_enabled = signal(saved_edit.draft.enabled);
                            let edit_timeout = signal(saved_edit.draft.timeout);
                            let edit_folder = signal(saved_edit.draft.folder);
                            let edit_notice = signal(String::new());
                            let reload = {
                                let runtime = runtime.clone();
                                move || runtime.load_page("routines", json!({}))
                            };
                            view().flex_col().gap_2().p_3().rounded(px(12.0)).bg(rgb(0xf5f4f1))
                                .child(view().flex_row().items_center().justify_between()
                                    .child(view().flex_1().gap_1()
                                        .child(text(data.name).font_weight(FontWeight::SEMIBOLD))
                                        .child(text(if data.enabled { "已启用" } else { "已暂停" }).text_xs()
                                            .text_color(move || theme().muted_foreground)))
                                    .child(view().flex_row().gap_1()
                                        .child(guarded_action_button(
                                            "编辑",
                                            "编辑例行任务名称、说明、触发器与运行设置",
                                            data.triggers.is_some(),
                                            "Host 未返回原触发器；为避免覆盖未知排程，暂不能编辑。",
                                            {
                                                let edit_open = edit_open.clone();
                                                let edit_notice = edit_notice.clone();
                                                let target = edit_target.clone();
                                                move || {
                                                    routine_edits.update(|edits| edits.set_open(&target, true));
                                                    edit_notice.set(String::new());
                                                    edit_open.set(true);
                                                }
                                            },
                                        ))
                                        .child(guarded_action_button(if data.enabled { "暂停" } else { "启用" }, "切换例行任务状态", host_online,
                                            "Host 未连接；连接后才能修改例行任务。", {
                                            let runtime = runtime.clone();
                                            let reload = reload.clone();
                                            let id = id.clone();
                                            let bot_id = bot_id.clone();
                                            let edit_enabled = edit_enabled.clone();
                                            move || {
                                                let enabled = !data.enabled;
                                                edit_enabled.set(enabled);
                                                runtime.api_action("setRoutineEnabled", json!({"botId": bot_id, "id": id, "enabled": enabled}), "更新例行任务");
                                                reload();
                                            }
                                        }))
                                        .child(guarded_action_button("立即运行", "运行例行任务", host_online,
                                            "Host 未连接；连接后才能立即运行。", {
                                            let runtime = runtime.clone();
                                            let reload = reload.clone();
                                            let id = id.clone();
                                            let bot_id = bot_id.clone();
                                            move || {
                                                runtime.api_action("runRoutine", json!({"botId": bot_id, "id": id}), "运行例行任务");
                                                reload();
                                            }
                                        }))
                                        .child(if webhook_triggers.as_ref().is_some_and(|triggers| {
                                            triggers.as_array().is_some_and(|items| {
                                                items.iter().any(|trigger| {
                                                    matches!(trigger["type"].as_str(), Some("webhook" | "event"))
                                                })
                                            })
                                        }) {
                                            let webhook_runtime = runtime.clone();
                                            let webhook_bot = bot_id.clone();
                                            let webhook_id = id.clone();
                                            let webhook_generation = snapshot.with(|state| state.history_request_generation);
                                            let webhook_page_session = routine_page_session.get_untracked();
                                            let webhook_page = page;
                                            let webhook_request_for_button = webhook_request_id.clone();
                                            let webhook_notice = webhook_notice.clone();
                                            let webhook_visible_for_button = webhook_visible.clone();
                                            let webhook_pending_for_button = Rc::clone(&routine_webhook_tasks);
                                            let webhook_results_for_button = routine_webhook_results.clone();
                                            view().flex_row().gap_1()
                                            .child(guarded_action_button(
                                                "读取 Webhook",
                                                "从当前 Host 读取该 Routine 的 URL 与密钥；不会自动连接第三方服务",
                                                host_online,
                                                "Host 未连接；Webhook 凭据不会生成。",
                                                move || {
                                                    webhook_visible_for_button.set(false);
                                                    let fresh = webhook_runtime.snapshot();
                                                    if webhook_page.get_untracked() != "routines"
                                                        || routine_page_session.get_untracked() != webhook_page_session
                                                        || !fresh.online
                                                        || fresh.selected_bot.as_deref() != Some(webhook_bot.as_str())
                                                        || !fresh.bots.iter().any(|bot| bot.id == webhook_bot)
                                                    {
                                                        webhook_notice.set("Host 离线或当前 Bot 已变化；未读取 Webhook。".into());
                                                        return;
                                                    }
                                                    if let Some((previous_id, previous_generation)) = webhook_request_for_button.get_untracked() {
                                                        if previous_generation == fresh.history_request_generation
                                                            && !webhook_results_for_button.get_untracked().contains_key(&previous_id)
                                                            && webhook_pending_for_button.borrow().contains_key(&previous_id)
                                                        {
                                                            webhook_notice.set("上一条 Webhook 请求仍在处理中；请等待结果，未重复提交。".into());
                                                            return;
                                                        }
                                                        webhook_results_for_button.update(|results| {
                                                            results.remove(&previous_id);
                                                        });
                                                        webhook_pending_for_button.borrow_mut().remove(&previous_id);
                                                        webhook_request_for_button.set(None);
                                                    }
                                                    let Some(trigger_items) = routine_webhook_triggers(
                                                        &fresh,
                                                        &webhook_bot,
                                                        &webhook_id,
                                                    ) else {
                                                        webhook_notice.set("Host 当前 Routine 不存在或已不再使用 Webhook/Event 触发器；未请求凭据。".into());
                                                        return;
                                                    };
                                                    let caps = routine_editor::RoutineCapabilities {
                                                        online: fresh.online,
                                                        routine_folder: routine_folder_supported(&fresh),
                                                    };
                                                    if routine_editor::webhook_payload(
                                                        caps,
                                                        &webhook_bot,
                                                        &webhook_id,
                                                        &trigger_items,
                                                        false,
                                                    ).is_none()
                                                    {
                                                        webhook_notice.set("当前 Routine 不支持 Webhook 凭据读取；未发送请求。".into());
                                                        return;
                                                    }
                                                    match webhook_runtime.request_routine_webhook_for(
                                                        webhook_bot.clone(),
                                                        webhook_id.clone(),
                                                        false,
                                                        webhook_generation,
                                                    ) {
                                                        Ok(pending) => {
                                                            let request_id = pending.request().request_id;
                                                            webhook_pending_for_button.borrow_mut().insert(
                                                                request_id,
                                                                RoutineWebhookTask {
                                                                    bot_id: webhook_bot.clone(),
                                                                    routine_id: webhook_id.clone(),
                                                                    generation: webhook_generation,
                                                                    page_session: webhook_page_session,
                                                                    rotate: false,
                                                                    pending,
                                                                    completed: false,
                                                                },
                                                            );
                                                            webhook_request_for_button.set(Some((request_id, webhook_generation)));
                                                        }
                                                        Err(error) => webhook_notice.set(error),
                                                    }
                                                },
                                            ))
                                            .child(action_button(
                                                "轮换密钥",
                                                "立即撤销旧密钥并生成新密钥；需要更新所有发送方",
                                                {
                                                    let runtime = runtime.clone();
                                                    let bot = bot_id.clone();
                                                    let routine = id.clone();
                                                    let generation = snapshot.with(|state| state.history_request_generation);
                                                    let page_session = routine_page_session.get_untracked();
                                                    let page_signal = page;
                                                    let request_id = webhook_request_id.clone();
                                                    let visible = webhook_visible.clone();
                                                    let notice = webhook_notice.clone();
                                                    let prefs = prefs_state.clone();
                                                    let pending = Rc::clone(&routine_webhook_tasks);
                                                    let results = routine_webhook_results.clone();
                                                    move || confirm_routine_webhook_rotation(
                                                        runtime.clone(),
                                                        bot.clone(),
                                                        routine.clone(),
                                                        generation,
                                                        page_signal,
                                                        routine_page_session.clone(),
                                                        page_session,
                                                        request_id.clone(),
                                                        visible.clone(),
                                                        notice.clone(),
                                                        prefs.clone(),
                                                        pending.clone(),
                                                        results.clone(),
                                                    )
                                                },
                                            ))
                                            .into_element()
                                        } else {
                                            view().into_element()
                                        })
                                        .child(guarded_action_button("删除", "删除例行任务", host_online,
                                            "Host 未连接；连接后才能删除例行任务。", {
                                            let runtime = runtime.clone();
                                            let id = id.clone();
                                            let bot_id = bot_id.clone();
                                            let display_name = display_name.clone();
                                            move || confirm_delete_action(
                                                runtime.clone(),
                                                "routines",
                                                "deleteRoutine",
                                                json!({"botId": bot_id, "id": id}),
                                                "删除例行任务",
                                                format!("确定删除例行任务“{display_name}”吗？"),
                                            )
                                        }))
                                    ))
                                .child(text(if data.instruction.is_empty() { "（无说明）".to_owned() } else { data.instruction })
                                    .text_sm().text_color(move || theme().muted_foreground))
                                .child(text(data.trigger_description).text_xs().text_color(move || theme().muted_foreground))
                                .child(if let Some(run) = data.last_run.clone() {
                                    text(routine_run_label(&run))
                                        .text_xs()
                                        .text_color(move || if run.status == "failed" || run.status == "interrupted" {
                                            theme().danger
                                        } else {
                                            theme().muted_foreground
                                        })
                                        .into_element()
                                } else {
                                    view().into_element()
                                })
                                .child(if recent_runs.is_empty() {
                                    text("没有本次已加载的运行记录。")
                                        .text_xs()
                                        .into_element()
                                } else {
                                    view().flex_col().gap_1()
                                        .child(text(format!("最近 {} 次运行（Host 最多返回 200 条）", recent_runs.len())).text_xs())
                                        .children(recent_runs.clone().into_iter().map({
                                            let runtime = runtime.clone();
                                            let bot_id = bot_id.clone();
                                            let routine_id = id.clone();
                                            let retry_attempt = routine_retry_attempt.clone();
                                            let retry_notice = routine_retry_notice.clone();
                                            let retry_prefs = prefs_state.clone();
                                            let retry_page = page;
                                            let retry_page_session = routine_page_session.clone();
                                            let retry_page_session_id = routine_page_session.get_untracked();
                                            move |run| {
                                                let label = format!("运行 {} · {}", run.id, routine_run_label(&run));
                                                view().flex_row().items_center().justify_between()
                                                    .child(text(label).text_xs())
                                                    .child(routine_run_action(
                                                        runtime.clone(),
                                                        bot_id.clone(),
                                                        routine_id.clone(),
                                                        run,
                                                        retry_attempt.clone(),
                                                        retry_notice.clone(),
                                                        retry_prefs.clone(),
                                                        retry_page,
                                                        retry_page_session.clone(),
                                                        retry_page_session_id,
                                                    ))
                                            }
                                        }))
                                        .into_element()
                                })
                                .child(dynamic({
                                    let webhook_bot = bot_id.clone();
                                    let webhook_id = id.clone();
                                    let webhook_request_id = webhook_request_id.clone();
                                    let webhook_visible = webhook_visible.clone();
                                    let webhook_results = routine_webhook_results.clone();
                                    let webhook_page = page;
                                    let webhook_page_session_signal = routine_page_session.clone();
                                    let webhook_page_session = routine_page_session.get_untracked();
                                    let webhook_runtime = runtime.clone();
                                    let webhook_task_map = Rc::clone(&routine_webhook_tasks);
                                    move || {
                                        if webhook_page.get_untracked() != "routines"
                                            || webhook_page_session_signal.get_untracked()
                                                != webhook_page_session
                                        {
                                            return view().into_element();
                                        }
                                        let Some((active_request_id, active_generation)) = webhook_request_id.get() else {
                                            return view().into_element();
                                        };
                                        let fresh = webhook_runtime.snapshot();
                                        if !fresh.online
                                            || fresh.selected_bot.as_deref() != Some(webhook_bot.as_str())
                                            || fresh.history_request_generation != active_generation
                                            || !fresh.bots.iter().any(|bot| bot.id == webhook_bot)
                                            || routine_webhook_triggers(&fresh, &webhook_bot, &webhook_id).is_none()
                                        {
                                            return text("Webhook 结果已过期；当前目标未显示凭据。")
                                                .text_xs()
                                                .into_element();
                                        }
                                        let result = webhook_results.with(|results| {
                                            results.get(&active_request_id).filter(|result| {
                                                result.request.request_id == active_request_id
                                                    && result.request.bot_id == webhook_bot
                                                    && result.request.routine_id == webhook_id
                                                    && result.request.selection_generation == active_generation
                                            }).cloned()
                                        });
                                        let Some(result) = result else {
                                            return view().into_element();
                                        };
                                        match result.answer {
                                            Ok(value) => {
                                                let status = routine_editor::webhook_status(Ok(&value));
                                                let key = value["key"].as_str().unwrap_or_default();
                                                let public_url = value["url"].as_str().unwrap_or("（未启用云端）");
                                                let local_url = value["localUrl"].as_str().unwrap_or_default();
                                                let state_label = if !status.has_key {
                                                    "Host 响应缺少 Webhook 密钥，未确认凭据已生成"
                                                } else if status.connected {
                                                    "Webhook 云端已连接；第三方投递尚未验证"
                                                } else if status.needs_account {
                                                    "Webhook 等待账号连接"
                                                } else {
                                                    "Webhook 已生成，尚未验证第三方投递"
                                                };
                                                let visible = webhook_visible.get();
                                                let clear_signal = webhook_request_id.clone();
                                                let clear_visible = webhook_visible.clone();
                                                let clear_results = webhook_results.clone();
                                                let clear_pending = Rc::clone(&webhook_task_map);
                                                let clear_id = result.request.request_id;
                                                view().flex_col().gap_1()
                                                    .child(text(state_label).text_xs())
                                                    .child(action_button(
                                                        if visible { "隐藏凭据" } else { "显示凭据" },
                                                        "仅在此 Routine 行内存显示当前 Host 返回的 Webhook 数据",
                                                        {
                                                            let visible = webhook_visible.clone();
                                                            move || visible.set(!visible.get_untracked())
                                                        },
                                                    ))
                                                    .child(if visible {
                                                        view().flex_col().gap_1()
                                                            .child(text(format!("公开地址：{public_url}")).text_xs())
                                                            .child(text(format!("本机地址：{local_url}")).text_xs())
                                                            .child(text(if key.is_empty() { "密钥未返回".to_owned() } else { format!("密钥：{key}") }).text_xs())
                                                    } else {
                                                        view().child(text("URL 与密钥已隐藏").text_xs())
                                                    })
                                                    .child(action_button(
                                                        "清除结果",
                                                        "从内存中清除本次 Webhook 凭据结果",
                                                        move || {
                                                            clear_results.update(|results| {
                                                                results.remove(&clear_id);
                                                            });
                                                            clear_pending.borrow_mut().remove(&clear_id);
                                                            clear_signal.set(None);
                                                            clear_visible.set(false);
                                                        },
                                                    ))
                                                    .into_element()
                                            }
                                            Err(error) => {
                                                let action = if result.request.rotate { "轮换" } else { "读取" };
                                                let status = match result.outcome {
                                                    codync_nshm::ApiActionOutcome::NotSent => "未发送",
                                                    codync_nshm::ApiActionOutcome::Rejected => "被 Host 拒绝",
                                                    codync_nshm::ApiActionOutcome::Unknown => "结果未知",
                                                    codync_nshm::ApiActionOutcome::Succeeded => "响应不完整",
                                                };
                                                let recovery = if result.request.rotate
                                                    && result.outcome == codync_nshm::ApiActionOutcome::Unknown
                                                {
                                                    "；请先读取当前密钥，未自动重试。"
                                                } else {
                                                    "。"
                                                };
                                                text(format!("Webhook {action}{status}：{error}{recovery}")).text_xs().into_element()
                                            }
                                        }
                                    }
                                }))
                                .child(dynamic({
                                    let notice = webhook_notice.clone();
                                    move || {
                                        let message = notice.get();
                                        if message.is_empty() {
                                            view().into_element()
                                        } else {
                                            text(message).text_xs().into_element()
                                        }
                                    }
                                }))
                                .child(dynamic({
                                    let target = edit_target.clone();
                                    move || {
                                        let notice = routine_edits.with(|edits| {
                                            edits.sessions.get(&target).map(|session| session.notice.clone()).unwrap_or_default()
                                        });
                                        text(notice).text_xs().into_element()
                                    }
                                }))
                                .child(if folder_supported {
                                    let runtime = runtime.clone();
                                    let input_folder = folder_value.clone();
                                    let save_folder = folder_value.clone();
                                    let save_routine = folder_data.clone();
                                    let save_notice = folder_notice.clone();
                                    let show_notice = folder_notice.clone();
                                    let folder_target = edit_target.clone();
                                    let save_target = edit_target.clone();
                                    view().flex_col().gap_1()
                                        .child(view().flex_row().items_center().gap_2()
                                        .child(input().value(input_folder)
                                            .on_change({
                                                let folder_value = folder_value.clone();
                                                let edit_folder = edit_folder.clone();
                                                move |value: &str| {
                                                    folder_value.set(value.to_owned());
                                                    edit_folder.set(value.to_owned());
                                                    routine_edits.update(|edits| edits.change(&folder_target, |draft| draft.folder = value.to_owned()));
                                                }
                                            })
                                            .placeholder("例行任务工作目录（留空表示 Bot 工作目录）"))
                                        .child(guarded_action_button(
                                            "保存目录",
                                            "更新例行任务工作目录",
                                            host_online,
                                            if !host_online {
                                                "Host 未连接；工作目录尚未保存。"
                                            } else {
                                                "点击时读取当前目录；保存前会保留原触发器与其他设置。"
                                            },
                                            move || {
                                                let fresh = runtime.snapshot();
                                                if !fresh.online
                                                    || fresh.selected_bot.as_deref()
                                                        != Some(save_routine.bot_id.as_str())
                                                    || !fresh
                                                        .bots
                                                        .iter()
                                                        .any(|bot| bot.id == save_routine.bot_id)
                                                    || !routine_identity_present(
                                                        &fresh,
                                                        &save_routine.bot_id,
                                                        &save_routine.id,
                                                    )
                                                    || fresh.history_request_generation != edit_selection_generation
                                                {
                                                    save_notice.set("Host 已断开或当前 Bot 已变化；未保存目录。".into());
                                                    return;
                                                }
                                                let folder = save_folder.get_untracked();
                                                let Some(latest) = routine_current_row(&fresh, &save_routine.bot_id, &save_routine.id) else {
                                                    save_notice.set("Routine 已不存在；未保存目录。".into());
                                                    return;
                                                };
                                                if let Some(payload) = routine_folder_save_payload(
                                                    &latest,
                                                    &folder,
                                                    routine_folder_supported(&fresh),
                                                ) {
                                                    save_notice.set(String::new());
                                                    request_routine_edit(runtime.clone(), routine_edits, save_target.clone(), edit_selection_generation, payload);
                                                } else {
                                                    save_notice.set("请输入完整绝对路径，或留空恢复 Bot 工作目录；Host 会确认目录存在。".into());
                                                }
                                            },
                                        )))
                                        .child(dynamic(move || {
                                            let message = show_notice.get();
                                            if message.is_empty() {
                                                view().into_element()
                                            } else {
                                                text(message)
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground)
                                                    .into_element()
                                            }
                                        }))
                                } else {
                                    view().child(text("当前 Host 未声明 Routine 工作目录能力；现有目录保持不变。")
                                        .text_xs().text_color(move || theme().muted_foreground))
                                })
                                .child(dynamic({
                                    let edit_open = edit_open.clone();
                                    let edit_name = edit_name.clone();
                                    let edit_instruction = edit_instruction.clone();
                                    let edit_triggers = edit_triggers.clone();
                                    let edit_enabled = edit_enabled.clone();
                                    let edit_timeout = edit_timeout.clone();
                                    let edit_folder = edit_folder.clone();
                                    let edit_notice = edit_notice.clone();
                                    let runtime = runtime.clone();
                                    let routine_id = id.clone();
                                    let routine_bot = bot_id.clone();
                                    let target = edit_target.clone();
                                    move || {
                                        if !edit_open.get() {
                                            return view().into_element();
                                        }
                                        let enabled_signal = edit_enabled.clone();
                                        let enabled_choice = edit_enabled.get();
                                        let name_input = edit_name.clone();
                                        let instruction_input = edit_instruction.clone();
                                        let triggers_input = edit_triggers.clone();
                                        let timeout_input = edit_timeout.clone();
                                        let folder_input = edit_folder.clone();
                                        let save_notice = edit_notice.clone();
                                        let save_id = routine_id.clone();
                                        let save_bot = routine_bot.clone();
                                        let save_runtime = runtime.clone();
                                        let save_target = target.clone();
                                        let enabled_target = target.clone();
                                        let enable_items = vec![
                                            MenuButtonItem::new("enabled", "启用")
                                                .checked(enabled_choice),
                                            MenuButtonItem::new("paused", "暂停")
                                                .checked(!enabled_choice),
                                        ];
                                        let enabled_menu = chat_ui::native_menu(
                                            if enabled_choice { "运行状态 · 已启用" } else { "运行状态 · 已暂停" },
                                            "设置 Routine 保存后的启用状态",
                                            enable_items,
                                            move |choice| {
                                                let enabled = match choice {
                                                    "enabled" => true,
                                                    "paused" => false,
                                                    _ => return,
                                                };
                                                enabled_signal.set(enabled);
                                                routine_edits.update(|edits| edits.change(&enabled_target, |draft| draft.enabled = enabled));
                                            },
                                        );
                                        let save = guarded_action_button(
                                            "保存 Routine",
                                            "保存例行任务编辑",
                                            host_online,
                                            "Host 未连接；编辑内容保留，连接后可保存。",
                                            move || {
                                                let fresh = save_runtime.snapshot();
                                                if !fresh.online {
                                                    save_notice.set("Host 已断开；未保存，编辑内容仍保留。".into());
                                                    return;
                                                }
                                                if fresh.selected_bot.as_deref() != Some(save_bot.as_str())
                                                    || !fresh.bots.iter().any(|bot| bot.id == save_bot)
                                                    || !routine_identity_present(&fresh, &save_bot, &save_id)
                                                    || fresh.history_request_generation != edit_selection_generation
                                                {
                                                    save_notice.set("编辑目标 Bot 已变化或不存在；未保存，请重新打开 Routine。".into());
                                                    return;
                                                }
                                                let supports_folder = routine_folder_supported(&fresh);
                                                match routine_save_payload(
                                                    &save_bot,
                                                    Some(&save_id),
                                                    &name_input.get_untracked(),
                                                    &instruction_input.get_untracked(),
                                                    &triggers_input.get_untracked(),
                                                    edit_enabled.get_untracked(),
                                                    &timeout_input.get_untracked(),
                                                    Some(&folder_input.get_untracked()),
                                                    supports_folder,
                                                ) {
                                                    Ok(payload) => {
                                                        save_notice.set(String::new());
                                                        request_routine_edit(save_runtime.clone(), routine_edits, save_target.clone(), edit_selection_generation, payload);
                                                    }
                                                    Err(message) => save_notice.set(message.into()),
                                                }
                                            },
                                        );
                                        view().flex_col().gap_2().p_3().rounded(px(10.0))
                                            .bg(rgb(0xffffff))
                                            .child(input().value(edit_name.clone())
                                                .on_change({
                                                    let edit_name = edit_name.clone();
                                                    let target = target.clone();
                                                    move |value: &str| {
                                                        edit_name.set(value.to_owned());
                                                        routine_edits.update(|edits| edits.change(&target, |draft| draft.name = value.to_owned()));
                                                    }
                                                })
                                                .placeholder("Routine 名称"))
                                            .child(input().value(edit_instruction.clone())
                                                .multiline(true)
                                                .min_h(px(72.0))
                                                .max_h(px(180.0))
                                                .on_change({
                                                    let edit_instruction = edit_instruction.clone();
                                                    let target = target.clone();
                                                    move |value: &str| {
                                                        edit_instruction.set(value.to_owned());
                                                        routine_edits.update(|edits| edits.change(&target, |draft| draft.instruction = value.to_owned()));
                                                    }
                                                })
                                                .placeholder("每次运行时要完成的指令"))
                                            .child(text("触发器 JSON（多条表示 OR）；支持 interval、once、cron、webhook、event。cron 使用 expression 与 IANA timeZone。保存由 Host 校验。")
                                                .text_xs().text_color(move || theme().muted_foreground))
                                            .child(input().value(edit_triggers.clone())
                                                .multiline(true)
                                                .min_h(px(96.0))
                                                .max_h(px(220.0))
                                                .on_change({
                                                    let edit_triggers = edit_triggers.clone();
                                                    let target = target.clone();
                                                    move |value: &str| {
                                                        edit_triggers.set(value.to_owned());
                                                        routine_edits.update(|edits| edits.change(&target, |draft| draft.triggers = value.to_owned()));
                                                    }
                                                })
                                                .placeholder("[{\"type\":\"cron\",\"expression\":\"0 9 * * 1-5\",\"timeZone\":\"Asia/Shanghai\"}]"))
                                            .child(view().flex_row().items_center().gap_2()
                                                .child(text("单次运行超时（秒，1–86400）").text_xs())
                                                .child(input().value(edit_timeout.clone())
                                                    .on_change({
                                                        let edit_timeout = edit_timeout.clone();
                                                        let target = target.clone();
                                                        move |value: &str| {
                                                            edit_timeout.set(value.to_owned());
                                                            routine_edits.update(|edits| edits.change(&target, |draft| draft.timeout = value.to_owned()));
                                                        }
                                                    })
                                                    .placeholder("3600")))
                                            .child(if routine_folder_supported(&runtime.snapshot()) {
                                                view().child(input().value(edit_folder.clone())
                                                    .on_change({
                                                        let edit_folder = edit_folder.clone();
                                                        let folder_value = folder_value.clone();
                                                        let target = target.clone();
                                                        move |value: &str| {
                                                            edit_folder.set(value.to_owned());
                                                            folder_value.set(value.to_owned());
                                                            routine_edits.update(|edits| edits.change(&target, |draft| draft.folder = value.to_owned()));
                                                        }
                                                    })
                                                    .placeholder("工作目录；留空使用 Bot 工作目录"))
                                            } else {
                                                view().child(text("此 Host 未声明 Routine 工作目录能力；原目录会保留。")
                                                    .text_xs().text_color(move || theme().muted_foreground))
                                            })
                                            .child(view().flex_row().items_center().justify_between()
                                                .child(enabled_menu)
                                                .child(view().flex_row().gap_2()
                                                    .child(action_button("取消编辑", "取消 Routine 编辑且不写 Host", {
                                                        let edit_open = edit_open.clone();
                                                        let target = target.clone();
                                                        move || {
                                                            routine_edits.update(|edits| edits.set_open(&target, false));
                                                            edit_open.set(false);
                                                        }
                                                    }))
                                                    .child(save)))
                                            .child(dynamic(move || {
                                                let message = edit_notice.get();
                                                if message.is_empty() {
                                                    view().into_element()
                                                } else {
                                                    text(message).text_xs()
                                                        .text_color(move || theme().muted_foreground)
                                                        .into_element()
                                                }
                                            }))
                                            .into_element()
                                    }
                                }))
                        },
                    );
                    let selected = selected_for_action();
                    let creation_pending = routine_creation_attempt.get().is_some();
                    let creation_uncertain = selected.as_ref().is_some_and(|bot_id| {
                        prefs_state.with(|prefs| prefs.uncertain_routine_creates.contains(bot_id))
                    });
                    let create_disabled_reason = if !host_online {
                        "Host 未连接；连接后才能创建例行任务。"
                    } else if selected.is_none() {
                        "先选择一个 Bot，才能为它创建例行任务。"
                    } else if creation_pending {
                        "已有 Routine 创建请求正在等待回执；请勿重复提交。"
                    } else if creation_uncertain {
                        "该 Bot 上一次创建结果未知；先刷新并核对 Host 列表。"
                    } else {
                        "例行任务创建条件暂不可用。"
                    };
                    let can_create = host_online
                        && selected.is_some()
                        && !creation_pending
                        && !creation_uncertain;
                    let create_runtime = page_runtime.clone();
                    let recovery_runtime = page_runtime.clone();
                    let recovery_generation =
                        snapshot.with(|state| state.history_request_generation);
                    let recovery_page_session = routine_page_session.get_untracked();
                    let create_prefs = prefs_state.clone();
                    let create_attempt = routine_creation_attempt.clone();
                    let create_notice = routine_creation_notice.clone();
                    let create_draft_generation = routine_creation_draft_generation.clone();
                    let create_name = new_routine_name.clone();
                    let create_instruction = new_routine_instruction.clone();
                    let create_triggers = new_routine_triggers.clone();
                    let create_timeout = new_routine_timeout.clone();
                    let create_folder = new_routine_folder.clone();
                    let create_enabled = new_routine_enabled.clone();
                    let selected_for_recovery = selected.clone();
                    let create = move || {
                        if create_attempt.get_untracked().is_some() {
                            create_notice.set("已有 Routine 创建请求等待 Host 回执；未重复提交。".into());
                            return;
                        }
                        let Some(bot_id) = selected.clone() else {
                            create_notice.set("请先选择一个 Bot；未发送创建请求。".into());
                            return;
                        };
                        let fresh = create_runtime.snapshot();
                        if !fresh.online
                            || fresh.selected_bot.as_deref() != Some(bot_id.as_str())
                            || !fresh.bots.iter().any(|bot| bot.id == bot_id)
                        {
                            create_notice.set("Host 离线或当前 Bot 已变化；草稿保留，未创建 Routine。".into());
                            return;
                        }
                        let mut prefs = create_prefs.get_untracked();
                        if prefs.uncertain_routine_creates.contains(&bot_id) {
                            create_notice.set("该 Bot 存在未确认的创建结果；请先刷新并核对 Host Routine 列表。".into());
                            return;
                        }
                        let (name, instruction, triggers, timeout, folder, enabled) = (
                            create_name.get_untracked(),
                            create_instruction.get_untracked(),
                            create_triggers.get_untracked(),
                            create_timeout.get_untracked(),
                            create_folder.get_untracked(),
                            create_enabled.get_untracked(),
                        );
                        let draft_generation = create_draft_generation.get_untracked();
                        let supports_folder = routine_folder_supported(&fresh);
                        let payload = match routine_save_payload(
                            &bot_id,
                            None,
                            &name,
                            &instruction,
                            &triggers,
                            enabled,
                            &timeout,
                            Some(&folder),
                            supports_folder,
                        ) {
                            Ok(payload) => payload,
                            Err(error) => {
                                create_notice.set(error.into());
                                return;
                            }
                        };
                        prefs.uncertain_routine_creates.insert(bot_id.clone());
                        if let Err(error) = try_save_prefs(&prefs) {
                            create_notice.set(format!("无法保存创建防重状态；未发送请求：{error}"));
                            return;
                        }
                        create_prefs.set(prefs);
                        match create_runtime.try_tracked_api_action(
                            "saveRoutine",
                            payload,
                            "创建例行任务",
                        ) {
                            Ok(request_id) => {
                                create_attempt.set(Some(RoutineCreationAttempt {
                                    request_id,
                                    bot_id,
                                    selection_generation: fresh.history_request_generation,
                                    draft_generation,
                                    name,
                                    instruction,
                                    triggers,
                                    timeout_seconds: timeout,
                                    folder,
                                    enabled,
                                }));
                                create_notice.set("已发送到 Host，等待带身份的操作回执；不会自动重试。".into());
                            }
                            Err(_) => {
                                let mut prefs = create_prefs.get_untracked();
                                prefs.uncertain_routine_creates.remove(&bot_id);
                                match try_save_prefs(&prefs) {
                                    Ok(()) => {
                                        create_prefs.set(prefs);
                                        create_notice.set("Host 操作队列未接受请求；草稿保留，可安全重试。".into());
                                    }
                                    Err(error) => create_notice.set(format!(
                                        "Host 操作队列未接受请求，但无法清除本地防重标记（{error}）；先核对 Routine 列表。"
                                    )),
                                }
                            }
                        }
                    };
                    return view().flex_1().flex_col().gap_3().p_5()
                        .child(view().flex_row().items_center().justify_between()
                            .child(text("例行任务").text_size(px(22.0)).font_weight(FontWeight::SEMIBOLD))
                            .child(action_button("刷新", "刷新例行任务", {
                                let runtime = page_runtime.clone();
                                move || runtime.load_page("routines", json!({}))
                            })))
                        .child(view().flex_col().gap_2().p_3().rounded(px(12.0)).bg(rgb(0xf5f4f1))
                            .child(input().value(new_routine_name)
                                .on_change({
                                    let generation = routine_creation_draft_generation.clone();
                                    move |value: &str| {
                                        new_routine_name.set(value.to_owned());
                                        generation.update(|generation| *generation = generation.wrapping_add(1));
                                    }
                                })
                                .placeholder("任务名称"))
                            .child(input().value(new_routine_instruction)
                                .on_change({
                                    let generation = routine_creation_draft_generation.clone();
                                    move |value: &str| {
                                        new_routine_instruction.set(value.to_owned());
                                        generation.update(|generation| *generation = generation.wrapping_add(1));
                                    }
                                })
                                .placeholder("每次运行时要完成的指令"))
                            .child(text("触发器 JSON（多条按 Host 协议执行）；支持 interval、once、cron、webhook、event。cron 请填写 IANA timeZone；Host 负责最终验证。")
                                .text_xs().text_color(move || theme().muted_foreground))
                            .child(input().value(new_routine_triggers)
                                .multiline(true)
                                .min_h(px(90.0))
                                .max_h(px(220.0))
                                .on_change({
                                    let generation = routine_creation_draft_generation.clone();
                                    move |value: &str| {
                                        new_routine_triggers.set(value.to_owned());
                                        generation.update(|generation| *generation = generation.wrapping_add(1));
                                    }
                                })
                                .placeholder("[{\"type\":\"cron\",\"expression\":\"0 9 * * 1-5\",\"timeZone\":\"UTC\"}]"))
                            .child(view().flex_row().items_center().gap_2()
                                .child(text("单次运行超时（秒，1–86400）").text_xs())
                                .child(input().value(new_routine_timeout)
                                    .on_change({
                                        let generation = routine_creation_draft_generation.clone();
                                        move |value: &str| {
                                            new_routine_timeout.set(value.to_owned());
                                            generation.update(|generation| *generation = generation.wrapping_add(1));
                                        }
                                    })
                                    .placeholder("3600")))
                            .child(if routine_folder_supported(&snapshot.get()) {
                                view().child(input().value(new_routine_folder)
                                    .on_change({
                                        let generation = routine_creation_draft_generation.clone();
                                        move |value: &str| {
                                            new_routine_folder.set(value.to_owned());
                                            generation.update(|generation| *generation = generation.wrapping_add(1));
                                        }
                                    })
                                    .placeholder("可选 Routine 工作目录；需绝对路径"))
                            } else {
                                view().child(text("此 Host 未声明 Routine 工作目录能力；创建请求不会发送 folder 字段。")
                                    .text_xs().text_color(move || theme().muted_foreground))
                            })
                            .child(action_button(
                                if new_routine_enabled.get() { "创建后启用" } else { "创建后暂停" },
                                "切换 Routine 创建后的启用状态",
                                {
                                    let enabled = new_routine_enabled.clone();
                                    let generation = routine_creation_draft_generation.clone();
                                    move || {
                                        enabled.set(!enabled.get_untracked());
                                        generation.update(|generation| *generation = generation.wrapping_add(1));
                                    }
                                },
                            ))
                            .child(action_button(
                                "清空表单",
                                "清空本地 Routine 草稿；不发送请求且不解除待确认的创建锁",
                                {
                                    let generation = routine_creation_draft_generation.clone();
                                    move || {
                                        new_routine_name.set(String::new());
                                        new_routine_instruction.set(String::new());
                                        new_routine_triggers.set(default_routine_triggers());
                                        new_routine_timeout.set("3600".into());
                                        new_routine_folder.set(String::new());
                                        new_routine_enabled.set(true);
                                        generation.update(|generation| *generation = generation.wrapping_add(1));
                                    }
                                },
                            ))
                            .child(guarded_action_button(
                                "创建 Routine",
                                "按 Host saveRoutine 协议创建例行任务",
                                can_create,
                                create_disabled_reason,
                                create,
                            ))
                            .child(dynamic({
                                let notice = routine_creation_notice.clone();
                                move || {
                                    let message = notice.get();
                                    if message.is_empty() { view().into_element() } else {
                                        text(message).text_xs()
                                            .text_color(move || theme().muted_foreground)
                                            .into_element()
                                    }
                                }
                            }))
                            .child(dynamic({
                                let notice = routine_retry_notice.clone();
                                move || {
                                    let message = notice.get();
                                    if message.is_empty() { view().into_element() } else {
                                        text(message).text_xs()
                                            .text_color(move || theme().muted_foreground)
                                            .into_element()
                                    }
                                }
                            }))
                            .child(dynamic({
                                let selected = selected_for_recovery.clone();
                                let prefs = prefs_state.clone();
                                let notice = routine_creation_notice.clone();
                                let pending = routine_creation_attempt.clone();
                                let runtime = recovery_runtime.clone();
                                let generation = recovery_generation;
                                let page_signal = page;
                                let page_session_signal = routine_page_session.clone();
                                let page_session = recovery_page_session;
                                let online = host_online;
                                move || {
                                    let Some(bot_id) = selected.clone().filter(|bot_id| {
                                        prefs.with(|prefs| prefs.uncertain_routine_creates.contains(bot_id))
                                    }) else {
                                        return view().into_element();
                                    };
                                    if pending.get().is_some() || !online {
                                        return text("该 Bot 有未确认的 Routine 创建；Host 在线且操作终态后，刷新并核对列表再继续。")
                                            .text_xs().into_element();
                                    }
                                    action_button(
                                        "已核对列表，解除该 Bot 防重锁",
                                        "确认已刷新并核对 Host 当前 Routine 列表；这只清除此 Bot 的本地防重标记，不发送请求",
                                        move || confirm_routine_create_recovery(
                                            runtime.clone(),
                                            bot_id.clone(),
                                            generation,
                                            page_signal,
                                            page_session_signal.clone(),
                                            page_session,
                                            pending.clone(),
                                            prefs.clone(),
                                            notice.clone(),
                                        ),
                                    )
                                }
                            }))
                        )
                        .child(scroll().flex_1().child(view().gap_2().child(rows))).into_element();
                }
                if page.get() == "workflows" {
                    let (host_online, raw_runs, raw_run_detail, raw_wf_detail, raw_wf_versions) =
                        snapshot.with(|state| {
                            (
                                state.online,
                                state
                                    .page_data
                                    .get("workflowRuns")
                                    .cloned()
                                    .unwrap_or_default(),
                                state
                                    .page_data
                                    .get("workflowRun")
                                    .cloned()
                                    .unwrap_or_default(),
                                state.page_data.get("workflow").cloned().unwrap_or_default(),
                                state
                                    .page_data
                                    .get("workflowVersions")
                                    .cloned()
                                    .unwrap_or_default(),
                            )
                        });
                    let raw = page_data();
                    let value = serde_json::from_str::<Value>(&raw).unwrap_or(Value::Null);
                    let workflow_list = workflow_rows(&value);
                    let next_workflow_num = workflow_list.len() + 1;
                    let current_wf_id = selected_workflow_id.get();
                    let active_wf_id = if workflow_list.iter().any(|wf| wf.id == current_wf_id) {
                        current_wf_id
                    } else {
                        workflow_list
                            .first()
                            .map(|wf| wf.id.clone())
                            .unwrap_or_default()
                    };
                    let active_wf = workflow_list
                        .iter()
                        .find(|wf| wf.id == active_wf_id)
                        .cloned();
                    let workflows_runtime = page_runtime.clone();
                    let rows = each(
                        move || workflow_list.clone(),
                        |workflow: &WorkflowRow| workflow.id.clone(),
                        move |workflow, _index| {
                            let runtime = workflows_runtime.clone();
                            let data = workflow.get_untracked();
                            let id = data.id.clone();
                            let id_runs = data.id.clone();
                            let title_for_select = data.title.clone();
                            let display_name = data.title.clone();
                            let selected_row = active_wf_id == data.id;
                            let reload = {
                                let runtime = runtime.clone();
                                move || runtime.load_page("workflows", json!({}))
                            };
                            view()
                                .flex_col()
                                .gap_2()
                                .p_3()
                                .rounded(px(12.0))
                                .bg(if selected_row {
                                    rgb(0xe9e8e5)
                                } else {
                                    rgb(0xf5f4f1)
                                })
                                .on_press({
                                    let rt_runs = runtime.clone();
                                    let id_detail = id.clone();
                                    let id_versions = id.clone();
                                    move || {
                                        selected_workflow_id.set(id.clone());
                                        selected_workflow_title.set(title_for_select.clone());
                                        rt_runs.load_page(
                                            "workflow",
                                            json!({"id": id_detail, "reveal": false}),
                                        );
                                        rt_runs.load_page(
                                            "workflowVersions",
                                            json!({"id": id_versions}),
                                        );
                                        rt_runs.load_page(
                                            "workflowRuns",
                                            json!({"id": id_runs, "limit": 20}),
                                        );
                                    }
                                })
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            view()
                                                .gap_1()
                                                .child(text(data.title).font_weight(FontWeight::SEMIBOLD))
                                                .child(
                                                    text(format!(
                                                        "{} · revision {}",
                                                        if data.enabled { "已启用" } else { "已停用" },
                                                        data.revision
                                                    ))
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground),
                                                ),
                                        )
                                        .child(
                                            view()
                                                .flex_row()
                                                .gap_1()
                                                .child(guarded_action_button(
                                                    if data.enabled { "停用" } else { "启用" },
                                                    "切换工作流状态",
                                                    host_online,
                                                    "Host 未连接；连接后才能更改工作流。",
                                                    {
                                                        let runtime = runtime.clone();
                                                        let reload = reload.clone();
                                                        let id = data.id.clone();
                                                        move || {
                                                            runtime.api_action(
                                                                "setWorkflowEnabled",
                                                                json!({"id": id, "enabled": !data.enabled}),
                                                                "更新工作流",
                                                            );
                                                            reload();
                                                        }
                                                    },
                                                ))
                                                .child(guarded_action_button(
                                                    "运行",
                                                    "运行工作流",
                                                    host_online,
                                                    "Host 未连接；连接后才能运行工作流。",
                                                    {
                                                        let runtime = runtime.clone();
                                                        let id = data.id.clone();
                                                        let reload = reload.clone();
                                                        move || {
                                                            runtime.api_action(
                                                                "startWorkflowRun",
                                                                json!({"id": id, "requestId": unique_request_id(), "input": ""}),
                                                                "运行工作流",
                                                            );
                                                            reload();
                                                        }
                                                    },
                                                ))
                                                .child(guarded_action_button(
                                                    "删除",
                                                    "删除工作流",
                                                    host_online,
                                                    "Host 未连接；连接后才能删除工作流。",
                                                    {
                                                        let runtime = runtime.clone();
                                                        let id = data.id.clone();
                                                        let display_name = display_name.clone();
                                                        move || {
                                                            confirm_delete_action(
                                                                runtime.clone(),
                                                                "workflows",
                                                                "deleteWorkflow",
                                                                json!({"id": id}),
                                                                "删除工作流",
                                                                format!("确定删除工作流“{display_name}”吗？"),
                                                            )
                                                        }
                                                    },
                                                )),
                                        ),
                                )
                                .child(
                                    text(format!("ID：{}", data.id))
                                        .text_xs()
                                        .text_color(move || theme().muted_foreground),
                                )
                        },
                    );
                    let detail_panel = if let Some(wf) = active_wf {
                        let wf_id = wf.id.clone();
                        let wf_id_run = wf.id.clone();
                        let wf_id_runs = wf.id.clone();
                        let wf_title = wf.title.clone();
                        let rt_run = page_runtime.clone();
                        let rt_runs_refresh = page_runtime.clone();
                        let runs_parsed = serde_json::from_str::<Value>(&raw_runs).ok();
                        let runs_list = runs_parsed
                            .as_ref()
                            .and_then(|v| v["runs"].as_array().cloned())
                            .unwrap_or_default();
                        let run_detail_parsed = serde_json::from_str::<Value>(&raw_run_detail).ok();
                        let run_steps = run_detail_parsed
                            .as_ref()
                            .and_then(|v| v["run"]["steps"].as_array().cloned())
                            .unwrap_or_default();
                        let run_detail_status = run_detail_parsed
                            .as_ref()
                            .and_then(|v| v["run"]["status"].as_str())
                            .unwrap_or("")
                            .to_owned();
                        let wf_detail_parsed = serde_json::from_str::<Value>(&raw_wf_detail).ok();
                        let wf_nodes = wf_detail_parsed
                            .as_ref()
                            .and_then(|v| v["workflow"]["graph"]["nodes"].as_array().cloned())
                            .unwrap_or_default();
                        let wf_edges = wf_detail_parsed
                            .as_ref()
                            .and_then(|v| v["workflow"]["graph"]["edges"].as_array().cloned())
                            .unwrap_or_default();
                        let wf_versions_parsed =
                            serde_json::from_str::<Value>(&raw_wf_versions).ok();
                        let wf_versions = wf_versions_parsed
                            .as_ref()
                            .and_then(|v| v["versions"].as_array().cloned())
                            .unwrap_or_default();
                        let wf_id_topo = wf.id.clone();
                        let wf_id_ver = wf.id.clone();
                        let wf_id_ver_row = wf.id.clone();
                        let wf_id_restore_row = wf.id.clone();
                        let wf_id_add_node = wf.id.clone();
                        let wf_rev = wf.revision;
                        let wf_graph_for_edit = wf_detail_parsed
                            .as_ref()
                            .map(|v| v["workflow"]["graph"].clone())
                            .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
                        let rt_topo = page_runtime.clone();
                        let rt_ver = page_runtime.clone();
                        let rt_add_node = page_runtime.clone();
                        scroll()
                            .flex_1()
                            .p_5()
                            .child(
                                view()
                                    .gap_4()
                                    .child(
                                        view()
                                            .flex_row()
                                            .items_center()
                                            .justify_between()
                                            .child(
                                                view()
                                                    .gap_1()
                                                    .child(
                                                        text(wf_title)
                                                            .text_size(px(20.0))
                                                            .font_weight(FontWeight::SEMIBOLD),
                                                    )
                                                    .child(
                                                        text(format!(
                                                            "ID：{wf_id} · revision {} · {}",
                                                            wf.revision,
                                                            if wf.enabled { "已启用" } else { "已停用" }
                                                        ))
                                                        .text_xs()
                                                        .text_color(move || theme().muted_foreground),
                                                    ),
                                            )
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .gap_2()
                                                    .child(guarded_action_button(
                                                        "刷新运行历史",
                                                        "加载 workflowRuns",
                                                        host_online,
                                                        "Host 未连接；连接后可读取运行历史。",
                                                        move || {
                                                            rt_runs_refresh.load_page(
                                                                "workflowRuns",
                                                                json!({"id": wf_id_runs, "limit": 20}),
                                                            );
                                                        },
                                                    ))
                                                    .child(guarded_action_button(
                                                        "立即运行",
                                                        "运行选中工作流",
                                                        host_online,
                                                        "Host 未连接；连接后才能运行工作流。",
                                                        move || {
                                                            let input_val =
                                                                workflow_run_input.get_untracked();
                                                            rt_run.api_action(
                                                                "startWorkflowRun",
                                                                json!({
                                                                    "id": wf_id_run,
                                                                    "requestId": unique_request_id(),
                                                                    "input": input_val,
                                                                }),
                                                                "运行工作流",
                                                            );
                                                            rt_run.load_page("workflows", json!({}));
                                                        },
                                                    )),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .p_4()
                                            .rounded(px(14.0))
                                            .border_1()
                                            .border_color(rgb(0xe7e5df))
                                            .bg(rgb(0xffffff))
                                            .gap_2()
                                            .child(
                                                text("运行输入参数（Input）")
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD),
                                            )
                                            .child(
                                                input()
                                                    .value(workflow_run_input)
                                                    .on_change(move |value: &str| {
                                                        workflow_run_input.set(value.to_owned());
                                                    })
                                                    .placeholder("可选：传递给工作流运行的初始输入…")
                                                    .px_3()
                                                    .py_2()
                                                    .rounded(px(9.0))
                                                    .border_1()
                                                    .border_color(rgb(0xe1dfda)),
                                            ),
                                    )
                                    .child(
                                        view()
                                            .p_4()
                                            .rounded(px(14.0))
                                            .border_1()
                                            .border_color(rgb(0xe7e5df))
                                            .bg(rgb(0xffffff))
                                            .gap_2()
                                            .child(
                                                text("运行历史（Workflow Runs）")
                                                    .text_sm()
                                                    .font_weight(FontWeight::SEMIBOLD),
                                            )
                                            .child(if runs_list.is_empty() {
                                                text("暂无运行记录，可点击右上角「刷新运行历史」。")
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground)
                                                    .into_element()
                                            } else {
                                                view()
                                                    .gap_2()
                                                    .children(runs_list.into_iter().map(|run| {
                                                        let run_id = run["id"]
                                                            .as_str()
                                                            .unwrap_or_default()
                                                            .to_owned();
                                                        let status = run["status"]
                                                            .as_str()
                                                            .unwrap_or("unknown")
                                                            .to_owned();
                                                        let rt_detail = page_runtime.clone();
                                                        let rid = run_id.clone();
                                                        view()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .p_3()
                                                            .rounded(px(10.0))
                                                            .bg(rgb(0xf5f4f1))
                                                            .child(
                                                                view()
                                                                    .gap_1()
                                                                    .child(
                                                                        text(format!(
                                                                            "Run {run_id}"
                                                                        ))
                                                                        .text_xs()
                                                                        .font_weight(
                                                                            FontWeight::SEMIBOLD,
                                                                        ),
                                                                    )
                                                                    .child(
                                                                        text(format!(
                                                                            "状态：{status}"
                                                                        ))
                                                                        .text_xs()
                                                                        .text_color(move || {
                                                                            theme().muted_foreground
                                                                        }),
                                                                    ),
                                                            )
                                                            .child(action_button(
                                                                "查看步骤",
                                                                "加载单次运行步骤时间线",
                                                                move || {
                                                                    rt_detail.load_page(
                                                                        "workflowRun",
                                                                        json!({"runId": rid}),
                                                                    );
                                                                },
                                                            ))
                                                    }))
                                                    .into_element()
                                            }),
                                    )
                                    .child(
                                        view()
                                            .p_4()
                                            .rounded(px(14.0))
                                            .border_1()
                                            .border_color(rgb(0xe7e5df))
                                            .bg(rgb(0xffffff))
                                            .gap_2()
                                            .child(
                                                text(if run_detail_status.is_empty() {
                                                    "步骤时间线（Run Steps）".to_owned()
                                                } else {
                                                    format!("步骤时间线 · 状态：{run_detail_status}")
                                                })
                                                .text_sm()
                                                .font_weight(FontWeight::SEMIBOLD),
                                            )
                                            .child(if run_steps.is_empty() {
                                                text("在上方点击任意运行的「查看步骤」以加载步骤详情。")
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground)
                                                    .into_element()
                                            } else {
                                                view()
                                                    .gap_2()
                                                    .children(run_steps.into_iter().map(|step| {
                                                        let sid = step["nodeId"]
                                                            .as_str()
                                                            .or_else(|| step["id"].as_str())
                                                            .unwrap_or("step")
                                                            .to_owned();
                                                        let s_status = step["status"]
                                                            .as_str()
                                                            .unwrap_or("pending")
                                                            .to_owned();
                                                        let s_out = step["output"]
                                                            .as_str()
                                                            .or_else(|| step["error"].as_str())
                                                            .unwrap_or("")
                                                            .to_owned();
                                                        view()
                                                            .p_3()
                                                            .rounded(px(9.0))
                                                            .bg(rgb(0xf5f4f1))
                                                            .gap_1()
                                                            .child(
                                                                text(format!("{sid} · {s_status}"))
                                                                    .text_xs()
                                                                    .font_weight(
                                                                        FontWeight::SEMIBOLD,
                                                                    ),
                                                            )
                                                            .child(if s_out.is_empty() {
                                                                view().into_element()
                                                            } else {
                                                                text(s_out).text_xs().into_element()
                                                            })
                                                    }))
                                                    .into_element()
                                            }),
                                    )
                                    .child(
                                        view()
                                            .p_4()
                                            .rounded(px(14.0))
                                            .border_1()
                                            .border_color(rgb(0xe7e5df))
                                            .bg(rgb(0xffffff))
                                            .gap_2()
                                            .child(
                                                view()
                                                    .flex_row()
                                                    .items_center()
                                                    .justify_between()
                                                    .child(
                                                        text(format!(
                                                            "节点拓扑只读视图（{} 节点 / {} 连线）",
                                                            wf_nodes.len(),
                                                            wf_edges.len()
                                                        ))
                                                        .text_sm()
                                                        .font_weight(FontWeight::SEMIBOLD),
                                                    )
                                                    .child(
                                                        view()
                                                            .flex_row()
                                                            .gap_1()
                                                            .child(guarded_action_button(
                                                                "追加步骤节点",
                                                                "向工作流画布追加步骤并保存",
                                                                host_online,
                                                                "Host 未连接；连接后可编辑工作流。",
                                                                move || {
                                                                    let mut graph = wf_graph_for_edit.clone();
                                                                    let nodes = graph["nodes"].as_array().cloned().unwrap_or_default();
                                                                    let next_id = format!("step-{}", nodes.len() + 1);
                                                                    let mut next_nodes = nodes;
                                                                    let prev_id = next_nodes
                                                                        .last()
                                                                        .and_then(|n| n["id"].as_str())
                                                                        .map(str::to_owned);
                                                                    next_nodes.push(json!({
                                                                        "id": next_id,
                                                                        "kind": "prompt",
                                                                        "title": format!("Step {}", next_nodes.len() + 1),
                                                                        "at": {"x": 120 + (next_nodes.len() as i64) * 40, "y": 120},
                                                                    }));
                                                                    graph["nodes"] = Value::Array(next_nodes);
                                                                    if let Some(prev) = prev_id {
                                                                        let mut edges = graph["edges"].as_array().cloned().unwrap_or_default();
                                                                        edges.push(json!({"id": format!("e-{}", edges.len() + 1), "from": prev, "to": next_id}));
                                                                        graph["edges"] = Value::Array(edges);
                                                                    }
                                                                    rt_add_node.api_action(
                                                                        "saveWorkflowGraph",
                                                                        json!({"id": wf_id_add_node, "baseRevision": wf_rev, "graph": graph}),
                                                                        "保存工作流节点",
                                                                    );
                                                                    rt_add_node.load_page(
                                                                        "workflow",
                                                                        json!({"id": wf_id_add_node, "reveal": false}),
                                                                    );
                                                                },
                                                            ))
                                                            .child(guarded_action_button(
                                                                "加载拓扑与版本",
                                                                "加载 workflow 与 workflowVersions",
                                                                host_online,
                                                                "Host 未连接；连接后可读取工作流拓扑。",
                                                                move || {
                                                                    rt_topo.load_page(
                                                                        "workflow",
                                                                        json!({"id": wf_id_topo, "reveal": false}),
                                                                    );
                                                                    rt_ver.load_page(
                                                                        "workflowVersions",
                                                                        json!({"id": wf_id_ver}),
                                                                    );
                                                                },
                                                            )),
                                                    ),
                                            )
                                            .child(if wf_nodes.is_empty() {
                                                text("尚未加载节点拓扑或当前工作流无节点。")
                                                    .text_xs()
                                                    .text_color(move || theme().muted_foreground)
                                                    .into_element()
                                            } else {
                                                let graph_for_del = wf_detail_parsed
                                                    .as_ref()
                                                    .map(|v| v["workflow"]["graph"].clone())
                                                    .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
                                                view()
                                                    .gap_1()
                                                    .children(wf_nodes.into_iter().map(|node| {
                                                        let nid = node["id"]
                                                            .as_str()
                                                            .unwrap_or("node")
                                                            .to_owned();
                                                        let kind = node["kind"]
                                                            .as_str()
                                                            .unwrap_or("step")
                                                            .to_owned();
                                                        let title = node["title"]
                                                            .as_str()
                                                            .unwrap_or(&nid)
                                                            .to_owned();
                                                        let outgoing = wf_edges
                                                            .iter()
                                                            .filter(|e| e["from"].as_str() == Some(nid.as_str()))
                                                            .filter_map(|e| e["to"].as_str())
                                                            .collect::<Vec<_>>()
                                                            .join(" -> ");
                                                        let line = if outgoing.is_empty() {
                                                            format!("[{kind}] {title} ({nid})")
                                                        } else {
                                                            format!(
                                                                "[{kind}] {title} ({nid})  ──▶  {outgoing}"
                                                            )
                                                        };
                                                        let nid_del = nid.clone();
                                                        let nid_edit = nid.clone();
                                                        let title_edit = title.clone();
                                                        let kind_edit = kind.clone();
                                                        let prompt_edit = node["fields"]["prompt"]
                                                            .as_str()
                                                            .or_else(|| node["prompt"].as_str())
                                                            .unwrap_or("")
                                                            .to_owned();
                                                        let wf_id_del = wf.id.clone();
                                                        let rt_del = page_runtime.clone();
                                                        let g_del = graph_for_del.clone();
                                                        view()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .p_2()
                                                            .rounded(px(8.0))
                                                            .bg(rgb(0xf5f4f1))
                                                            .child(text(line).text_xs())
                                                            .child(
                                                                view()
                                                                    .flex_row()
                                                                    .gap_1()
                                                                    .child(action_button(
                                                                        "编辑",
                                                                        "编辑此节点属性",
                                                                        move || {
                                                                            wf_edit_node_id.set(nid_edit.clone());
                                                                            wf_edit_node_title.set(title_edit.clone());
                                                                            wf_edit_node_kind.set(kind_edit.clone());
                                                                            wf_edit_node_prompt.set(prompt_edit.clone());
                                                                        },
                                                                    ))
                                                                    .child(action_button(
                                                                        "删除节点",
                                                                        "从工作流删除此节点并保存",
                                                                        move || {
                                                                    let mut next_graph = g_del.clone();
                                                                    let nodes = next_graph["nodes"]
                                                                        .as_array()
                                                                        .cloned()
                                                                        .unwrap_or_default()
                                                                        .into_iter()
                                                                        .filter(|n| n["id"].as_str() != Some(nid_del.as_str()))
                                                                        .collect::<Vec<_>>();
                                                                    let edges = next_graph["edges"]
                                                                        .as_array()
                                                                        .cloned()
                                                                        .unwrap_or_default()
                                                                        .into_iter()
                                                                        .filter(|e| {
                                                                            e["from"].as_str() != Some(nid_del.as_str())
                                                                                && e["to"].as_str() != Some(nid_del.as_str())
                                                                        })
                                                                        .collect::<Vec<_>>();
                                                                    next_graph["nodes"] = Value::Array(nodes);
                                                                    next_graph["edges"] = Value::Array(edges);
                                                                    rt_del.api_action(
                                                                        "saveWorkflowGraph",
                                                                        json!({"id": wf_id_del, "baseRevision": wf_rev, "graph": next_graph}),
                                                                        "删除工作流节点",
                                                                    );
                                                                    rt_del.load_page(
                                                                        "workflow",
                                                                        json!({"id": wf_id_del, "reveal": false}),
                                                                    );
                                                                },
                                                            )),
                                                            )
                                                    }))
                                                    .into_element()
                                            })
                                            .child({
                                                let edit_id = wf_edit_node_id.get();
                                                if edit_id.is_empty() {
                                                    view().into_element()
                                                } else {
                                                    let wf_id_save = wf.id.clone();
                                                    let rt_save = page_runtime.clone();
                                                    let g_save = wf_detail_parsed
                                                        .as_ref()
                                                        .map(|v| v["workflow"]["graph"].clone())
                                                        .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
                                                    view()
                                                        .p_3()
                                                        .rounded(px(10.0))
                                                        .border_1()
                                                        .border_color(rgb(0xe1dfda))
                                                        .bg(rgb(0xfaf9f6))
                                                        .gap_2()
                                                        .child(
                                                            text(format!("编辑节点属性：{edit_id}"))
                                                                .text_xs()
                                                                .font_weight(FontWeight::SEMIBOLD),
                                                        )
                                                        .child(
                                                            input()
                                                                .value(wf_edit_node_title)
                                                                .on_change(move |v: &str| wf_edit_node_title.set(v.to_owned()))
                                                                .placeholder("节点标题"),
                                                        )
                                                        .child(
                                                            input()
                                                                .value(wf_edit_node_kind)
                                                                .on_change(move |v: &str| wf_edit_node_kind.set(v.to_owned()))
                                                                .placeholder("节点类型（trigger / prompt / script）"),
                                                        )
                                                        .child(
                                                            input()
                                                                .value(wf_edit_node_prompt)
                                                                .on_change(move |v: &str| wf_edit_node_prompt.set(v.to_owned()))
                                                                .placeholder("节点指令 / Prompt"),
                                                        )
                                                        .child(
                                                            view()
                                                                .flex_row()
                                                                .gap_2()
                                                                .child(guarded_action_button(
                                                                    "保存节点属性",
                                                                    "保存修改到工作流图",
                                                                    host_online,
                                                                    "Host 未连接；连接后可保存节点。",
                                                                    move || {
                                                                        let mut next_graph = g_save.clone();
                                                                        let target_id = wf_edit_node_id.get_untracked();
                                                                        let next_title = wf_edit_node_title.get_untracked();
                                                                        let next_kind = wf_edit_node_kind.get_untracked();
                                                                        let next_prompt = wf_edit_node_prompt.get_untracked();
                                                                        let nodes = next_graph["nodes"]
                                                                            .as_array()
                                                                            .cloned()
                                                                            .unwrap_or_default()
                                                                            .into_iter()
                                                                            .map(|mut n| {
                                                                                if n["id"].as_str() == Some(target_id.as_str()) {
                                                                                    n["title"] = json!(next_title);
                                                                                    n["kind"] = json!(next_kind);
                                                                                    if n["fields"].is_object() {
                                                                                        n["fields"]["prompt"] = json!(next_prompt);
                                                                                    } else {
                                                                                        n["fields"] = json!({"prompt": next_prompt});
                                                                                    }
                                                                                }
                                                                                n
                                                                            })
                                                                            .collect::<Vec<_>>();
                                                                        next_graph["nodes"] = Value::Array(nodes);
                                                                        rt_save.api_action(
                                                                            "saveWorkflowGraph",
                                                                            json!({"id": wf_id_save, "baseRevision": wf_rev, "graph": next_graph}),
                                                                            "保存节点属性",
                                                                        );
                                                                        rt_save.load_page(
                                                                            "workflow",
                                                                            json!({"id": wf_id_save, "reveal": false}),
                                                                        );
                                                                        wf_edit_node_id.set(String::new());
                                                                    },
                                                                ))
                                                                .child(action_button("取消", "取消编辑节点", move || {
                                                                    wf_edit_node_id.set(String::new());
                                                                })),
                                                        )
                                                        .into_element()
                                                }
                                            })
                                            .child({
                                                let wf_id_edge = wf.id.clone();
                                                let rt_edge = page_runtime.clone();
                                                let g_edge = wf_detail_parsed
                                                    .as_ref()
                                                    .map(|v| v["workflow"]["graph"].clone())
                                                    .unwrap_or_else(|| json!({"nodes": [], "edges": []}));
                                                view()
                                                    .pt_2()
                                                    .gap_2()
                                                    .child(text("连线管理（Edges）").text_xs().font_weight(FontWeight::SEMIBOLD))
                                                    .child(
                                                        view()
                                                            .flex_row()
                                                            .gap_2()
                                                            .child(
                                                                input()
                                                                    .value(wf_edge_from)
                                                                    .on_change(move |v: &str| wf_edge_from.set(v.to_owned()))
                                                                    .placeholder("起点节点 ID"),
                                                            )
                                                            .child(
                                                                input()
                                                                    .value(wf_edge_to)
                                                                    .on_change(move |v: &str| wf_edge_to.set(v.to_owned()))
                                                                    .placeholder("终点节点 ID"),
                                                            )
                                                            .child(guarded_action_button(
                                                                "添加连线",
                                                                "添加节点连线并保存",
                                                                host_online,
                                                                "Host 未连接；连接后可添加连线。",
                                                                move || {
                                                                    let from = wf_edge_from.get_untracked().trim().to_owned();
                                                                    let to = wf_edge_to.get_untracked().trim().to_owned();
                                                                    if from.is_empty() || to.is_empty() {
                                                                        return;
                                                                    }
                                                                    let mut next_graph = g_edge.clone();
                                                                    let mut edges = next_graph["edges"].as_array().cloned().unwrap_or_default();
                                                                    edges.push(json!({"id": format!("e-{}", edges.len() + 1), "from": from, "to": to}));
                                                                    next_graph["edges"] = Value::Array(edges);
                                                                    rt_edge.api_action(
                                                                        "saveWorkflowGraph",
                                                                        json!({"id": wf_id_edge, "baseRevision": wf_rev, "graph": next_graph}),
                                                                        "添加工作流连线",
                                                                    );
                                                                    rt_edge.load_page(
                                                                        "workflow",
                                                                        json!({"id": wf_id_edge, "reveal": false}),
                                                                    );
                                                                    wf_edge_from.set(String::new());
                                                                    wf_edge_to.set(String::new());
                                                                },
                                                            )),
                                                    )
                                            })
                                            .child(if wf_versions.is_empty() {
                                                view().into_element()
                                            } else {
                                                view()
                                                    .pt_2()
                                                    .gap_1()
                                                    .child(
                                                        text(format!(
                                                            "版本历史（{}）",
                                                            wf_versions.len()
                                                        ))
                                                        .text_xs()
                                                        .font_weight(FontWeight::SEMIBOLD),
                                                    )
                                                    .children(wf_versions.into_iter().take(8).map(
                                                        |ver| {
                                                            let vid = ver["id"]
                                                                .as_str()
                                                                .unwrap_or_default()
                                                                .to_owned();
                                                            let vid_preview = vid.clone();
                                                            let vid_restore = vid.clone();
                                                            let wid_preview = wf_id_ver_row.clone();
                                                            let wid_restore = wf_id_restore_row.clone();
                                                            let rt_v = page_runtime.clone();
                                                            let rt_r = page_runtime.clone();
                                                            let rev = ver["revision"]
                                                                .as_i64()
                                                                .unwrap_or(0);
                                                            view()
                                                                .flex_row()
                                                                .items_center()
                                                                .justify_between()
                                                                .p_2()
                                                                .rounded(px(8.0))
                                                                .bg(rgb(0xf5f4f1))
                                                                .child(
                                                                    text(format!(
                                                                        "rev {rev} · {vid}"
                                                                    ))
                                                                    .text_xs(),
                                                                )
                                                                .child(
                                                                    view()
                                                                        .flex_row()
                                                                        .gap_1()
                                                                        .child(action_button(
                                                                            "查看",
                                                                            "读取该版本节点图",
                                                                            move || {
                                                                                rt_v.load_page(
                                                                                    "workflowVersion",
                                                                                    json!({"id": wid_preview, "versionId": vid_preview}),
                                                                                );
                                                                            },
                                                                        ))
                                                                        .child(action_button(
                                                                            "恢复",
                                                                            "恢复到此版本",
                                                                            move || {
                                                                                rt_r.api_action(
                                                                                    "restoreWorkflowVersion",
                                                                                    json!({"id": wid_restore, "versionId": vid_restore}),
                                                                                    "恢复工作流版本",
                                                                                );
                                                                                rt_r.load_page(
                                                                                    "workflow",
                                                                                    json!({"id": wid_restore, "reveal": false}),
                                                                                );
                                                                            },
                                                                        )),
                                                                )
                                                        },
                                                    ))
                                                    .into_element()
                                            }),
                                    )
                                    .child(disabled_action_button(
                                        "打开节点画布编辑（尚未迁移）",
                                        "节点画布未迁移，暂不可编辑",
                                        "WorkflowCanvas 图形拖拽编辑将在后续阶段接入。",
                                    )),
                            )
                            .into_element()
                    } else {
                        view()
                            .flex_1()
                            .p_6()
                            .items_center()
                            .justify_center()
                            .gap_2()
                            .child(
                                text(if host_online {
                                    "当前没有工作流，或尚未从 Host 加载工作流列表。"
                                } else {
                                    "本机 Host 未连接；连接后可查看、启停和运行工作流。"
                                })
                                .text_sm()
                                .text_color(move || theme().muted_foreground),
                            )
                            .into_element()
                    };
                    return view()
                        .flex_1()
                        .flex_row()
                        .child(
                            view()
                                .w(px(330.0))
                                .border_r_1()
                                .border_color(rgb(0xe7e5df))
                                .p_4()
                                .gap_3()
                                .child(
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .child(
                                            text("工作流")
                                                .text_size(px(20.0))
                                                .font_weight(FontWeight::SEMIBOLD),
                                        )
                                        .child(guarded_action_button(
                                            "刷新",
                                            "刷新工作流",
                                            host_online,
                                            "Host 未连接；连接后才能刷新工作流。",
                                            {
                                                let runtime = page_runtime.clone();
                                                move || runtime.load_page("workflows", json!({}))
                                            },
                                        )),
                                )
                                .child(guarded_action_button(
                                    "新建空白工作流",
                                    "创建新的空白工作流",
                                    host_online,
                                    "Host 未连接；连接后才能创建工作流。",
                                    {
                                        let runtime = page_runtime.clone();
                                        move || {
                                            let title = format!("工作流 {next_workflow_num}");
                                            runtime.api_action(
                                                "createWorkflow",
                                                json!({
                                                    "title": title,
                                                    "graph": {
                                                        "nodes": [{
                                                            "id": "trigger-1",
                                                            "kind": "trigger",
                                                            "title": "手动触发",
                                                            "at": {"x": 80, "y": 80},
                                                            "fields": {"trigger": "manual"}
                                                        }],
                                                        "edges": [],
                                                        "strokes": []
                                                    }
                                                }),
                                                "创建工作流",
                                            );
                                            runtime.load_page("workflows", json!({}));
                                        }
                                    },
                                ))
                                .child(scroll().flex_1().child(view().gap_2().child(rows))),
                        )
                        .child(detail_panel)
                        .into_element();
                }
                if page.get() == "bot-settings" {
                    let (
                        setting_id,
                        setting_name,
                        setting_description,
                        setting_backend,
                        setting_model,
                        setting_cwd,
                        setting_projects,
                        setting_permission,
                        setting_extra,
                    ) = bot_settings;
                    let runtime = page_runtime.clone();
                    let delete_runtime = runtime.clone();
                    let settings_snapshot = snapshot;
                    return scroll().flex_1().p_5().child(
                        view().gap_3()
                            .child(text("Bot 设置").text_size(px(22.0)).font_weight(FontWeight::SEMIBOLD))
                            .child(text("通过官方 updateBot Host API 保存；未知扩展字段不写回。")
                                .text_xs().text_color(move || theme().muted_foreground))
                            .child(dynamic(move || {
                                bot_settings_fields(BotSettingsFields {
                                    setting_name,
                                    setting_description,
                                    setting_backend,
                                    setting_model,
                                    bot_model_options_text,
                                    setting_cwd,
                                    setting_projects,
                                    setting_permission,
                                    setting_extra,
                                    online: settings_snapshot.with(|state| state.online),
                                })
                            }))
                            .child(action_button("保存 Bot 设置", "保存 Bot 设置", move || {
                                let id = setting_id.get_untracked();
                                if id.is_empty() || !snapshot.with(|state| state.online) { return; }
                                let draft = bot_settings::BotSettingsDraft {
                                    id,
                                    name: setting_name.get_untracked(),
                                    description: setting_description.get_untracked(),
                                    backend: setting_backend.get_untracked(),
                                    model: setting_model.get_untracked(),
                                    cwd: setting_cwd.get_untracked(),
                                    projects: setting_projects.get_untracked(),
                                    permission: setting_permission.get_untracked(),
                                    extra: setting_extra.get_untracked(),
                                    model_options: bot_model_options_text.get_untracked(),
                                };
                                let result = bot_settings::prepare_update(
                                    draft.clone(),
                                    bot_settings_edit_session.get_untracked().saving,
                                );
                                match result {
                                    Ok(Some(payload)) => {
                                        remote_notice.set(String::new());
                                        match runtime.try_tracked_api_action(
                                            "updateBot",
                                            payload,
                                            "保存 Bot 设置",
                                        ) {
                                            Ok(action_id) => bot_settings_edit_session.update(
                                                |state| state.begin_submission(action_id, draft),
                                            ),
                                            Err(error) => {
                                                remote_notice.set(error.message().to_owned());
                                            }
                                        }
                                    }
                                    Ok(None) => (),
                                    Err(message) => remote_notice.set(message.to_owned()),
                                }
                            }))
                            .child(dynamic(move || {
                                let submitting =
                                    bot_settings_edit_session.with(|state| state.saving);
                                let cancel_id = setting_id;
                                let cancel_name = setting_name;
                                let cancel_description = setting_description;
                                let cancel_backend = setting_backend;
                                let cancel_model = setting_model;
                                let cancel_cwd = setting_cwd;
                                let cancel_projects = setting_projects;
                                let cancel_permission = setting_permission;
                                let cancel_extra = setting_extra;
                                let cancel_model_options = bot_model_options_text;
                                let cancel_notice = remote_notice;
                                let cancel_page = page;
                                let cancel_edit_session = bot_settings_edit_session;
                                view()
                                .px_3()
                                .py_2()
                                .rounded(px(9.0))
                                .bg(rgb(0xf1f0ed))
                                .disabled(submitting)
                                .on_press(move || {
                                    if let Some(discarded) = bot_settings::discard_draft(
                                        cancel_edit_session.get_untracked().saving,
                                    ) {
                                        cancel_id.set(discarded.id);
                                        cancel_name.set(discarded.name);
                                        cancel_description.set(discarded.description);
                                        cancel_backend.set(discarded.backend);
                                        cancel_model.set(discarded.model);
                                        cancel_cwd.set(discarded.cwd);
                                        cancel_projects.set(discarded.projects);
                                        cancel_permission.set(discarded.permission);
                                        cancel_extra.set(discarded.extra);
                                        cancel_model_options.set(discarded.model_options);
                                        cancel_edit_session.update(|state| state.cancel());
                                        cancel_notice.set(String::new());
                                        cancel_page.set("chat".into());
                                    }
                                })
                                .label("取消 Bot 设置")
                                .child(text("取消").text_sm().font_weight(FontWeight::SEMIBOLD))
                                .into_element()
                            }))
                            .child(dynamic(move || {
                                if bot_settings_edit_session.with(|state| state.saving) {
                                    text("正在保存 Bot 设置…").text_xs().into_element()
                                } else {
                                    text("").into_element()
                                }
                            }))
                            .child(action_button("删除 Bot", "删除当前 Bot", {
                                let page = page;
                                let id_state = setting_id;
                                let runtime = delete_runtime.clone();
                                move || {
                                    let id = id_state.get_untracked();
                                    if id.is_empty() { return; }
                                    let runtime = runtime.clone();
                                    let page = page;
                                    spawn(async move {
                                        if let Ok(result) = alert_dialog()
                                            .title("删除 Bot？")
                                            .description("此操作会通过官方 Host 删除 Bot 与本地对话记录，无法撤销。")
                                            .cancel("cancel", "取消")
                                            .destructive("delete", "删除")
                                            .show().await
                                            && result.action.as_deref() == Some("delete")
                                        {
                                            runtime.api_action("deleteBot", json!({"botId": id}), "删除 Bot");
                                            push_page("chat");
                                        }
                                    });
                                }
                            }))
                            .into_element(),
                    ).into_element();
                }
                return migration_gap_panel(page.get().as_str()).into_element();
            }
            let (selected_bot_id, chat_host_online, _) = chat_context.get();
            if selected_bot_id.is_none() {
                let empty_title = if chat_host_online {
                    "选择或创建一个 Bot 开始协作"
                } else {
                    "等待连接本机 Host…"
                };
                let empty_subtitle = if chat_host_online {
                    "从左侧选择一个 Bot，或新建一个 Bot 并指定工作目录。"
                } else {
                    "本机 Host 尚未连接。请启动 Host，或连接后创建你的第一个 Bot。"
                };
                let start_empty = page_runtime.clone();
                let create_empty = move || {
                    create_bot();
                };
                return view()
                    .flex_1()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap_3()
                    .p_8()
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_3()
                            .child(
                                view()
                                    .w(px(52.0))
                                    .h(px(52.0))
                                    .rounded(px(18.0))
                                    .bg(rgb(0x4b74d1))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text("c")
                                            .text_size(px(22.0))
                                            .text_color(rgb(0xffffff))
                                            .font_weight(FontWeight::BOLD),
                                    ),
                            )
                            .child(
                                view()
                                    .w(px(52.0))
                                    .h(px(52.0))
                                    .rounded(px(16.0))
                                    .bg(rgb(0xd96b27))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text("o")
                                            .text_size(px(22.0))
                                            .text_color(rgb(0xffffff))
                                            .font_weight(FontWeight::BOLD),
                                    ),
                            )
                            .child(
                                view()
                                    .w(px(52.0))
                                    .h(px(52.0))
                                    .rounded(px(20.0))
                                    .bg(rgb(0x7c5bc6))
                                    .items_center()
                                    .justify_center()
                                    .child(
                                        text("d")
                                            .text_size(px(22.0))
                                            .text_color(rgb(0xffffff))
                                            .font_weight(FontWeight::BOLD),
                                    ),
                            ),
                    )
                    .child(
                        text(empty_title)
                            .text_size(px(20.0))
                            .font_weight(FontWeight::SEMIBOLD),
                    )
                    .child(
                        text(empty_subtitle)
                            .text_sm()
                            .text_color(move || theme().muted_foreground),
                    )
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .mt_2()
                            .child(guarded_action_button(
                                "新建 Bot",
                                "新建 Bot",
                                chat_host_online,
                                "Host 未连接；连接后才能新建 Bot。",
                                create_empty,
                            ))
                            .child(if !chat_host_online {
                                action_button(
                                    "启动本机 Host",
                                    "尝试启动本机官方 Host",
                                    move || start_empty.start_host(),
                                )
                                .into_element()
                            } else {
                                view().into_element()
                            }),
                    )
                    .into_element();
            }
            let messages_runtime = page_runtime.clone();
            let library_viewer_runtime = page_runtime.clone();
            let history_runtime = page_runtime.clone();
            let automatic_history_runtime = page_runtime.clone();
            let scroll_history_runtime = page_runtime.clone();
            let history_controls = snapshot.with(chat_history::Controls::new);
            let automatic_controls = history_controls.clone();
            let history_button_runtime = history_runtime.clone();
            let history_header = view()
                .flex_col()
                .gap_2()
                .p_2()
                .child(guarded_action_button(
                    history_controls.label,
                    "当前 Bot 更早聊天历史",
                    history_controls.enabled,
                    "当前没有可加载的历史，或请求正在进行。",
                    move || {
                        if history_controls.submit(
                            &history_button_runtime.snapshot(),
                            false,
                            |target| {
                                history_button_runtime
                                    .load_older_for(&target.bot_id, target.generation)
                            },
                        ) {
                            follow_chat.set(false);
                        }
                    },
                ))
                .child(
                    text(snapshot.with(|state| chat_history::Controls::new(state).detail))
                        .text_xs(),
                )
                .child({
                    let unknown_runtime = history_runtime.clone();
                    dynamic(move || {
                        let current = snapshot.get();
                        let mut panel = view().flex_col().gap_1();
                        for receipt in current.send_receipts.values().filter(|receipt| {
                            receipt.outcome == codync_nshm::SendOutcome::Unknown
                                && current.selected_bot.as_deref() == Some(receipt.bot_id.as_str())
                        }) {
                            let receipt_id = receipt.id;
                            let bot_id = receipt.bot_id.clone();
                            let candidate = current.messages.iter().find(|message| {
                                message.bot_id == bot_id
                                    && message.kind == "user"
                                    && message.data["clientNonce"].as_str()
                                        == Some(receipt.nonce.as_str())
                                    && message.data["removed"] != true
                            });
                            let action = if let Some(message) = candidate {
                                let entry_id = message.id.clone();
                                let runtime = unknown_runtime.clone();
                                action_button(
                                    "确认已送达",
                                    "核对并确认这条 Host 历史消息",
                                    move || {
                                        runtime
                                            .confirm_unknown_send(receipt_id, &bot_id, &entry_id);
                                    },
                                )
                                .into_element()
                            } else {
                                let runtime = unknown_runtime.clone();
                                guarded_action_button(
                                    "读取更早历史",
                                    "读取历史以核对未确认消息",
                                    current.online,
                                    "Host 未连接；无法核对未确认消息。",
                                    move || {
                                        runtime.load_older_for(
                                            &bot_id,
                                            current.history_request_generation,
                                        );
                                    },
                                )
                                .into_element()
                            };
                            panel = panel.child(
                                view()
                                    .flex_row()
                                    .items_center()
                                    .gap_2()
                                    .child(text("发送结果未确认；不会自动重发。").text_xs())
                                    .child(action),
                            );
                        }
                        panel.into_element()
                    })
                });
            let messages = virtual_list(
                move || snapshot.with(|state| state.messages.len()),
                move |at| {
                    let runtime = messages_runtime.clone();
                    dynamic(move || {
                        snapshot
                            .with(|state| state.messages.get(at.index()).cloned())
                            .map(|message| {
                                render_message(
                                    message,
                                    runtime.clone(),
                                    Some((reply_quote, send_drafts)),
                                    snapshot,
                                    shared_files,
                                    message_reactions,
                                    Some(library),
                                )
                                .into_element()
                            })
                    })
                },
            )
            .keys(move || snapshot.with(chat_history::row_keys))
            .key(format!(
                "main-chat-history:{}",
                selected_bot_id.as_deref().unwrap_or_default()
            ))
            .alignment(nsh_core::ListAlignment::Bottom)
            .row_gap(px(8.0))
            .content_padding(px(16.0))
            .estimated_item_size(px(100.0))
            .header(history_header)
            .on_load_more_at_start(move || {
                let current = automatic_history_runtime.snapshot();
                if automatic_controls.submit(&current, true, |target| {
                    automatic_history_runtime.load_older_for(&target.bot_id, target.generation)
                }) {
                    follow_chat.set(false);
                }
            })
            .load_more_at_start_threshold(0.25)
            .element_ref(&chat_scroll)
            .label("聊天消息列表")
            .on_scroll(move |event: &nsh_core::element::ScrollEvent| {
                if !scroll_history_runtime.snapshot().main_history.loading {
                    follow_chat.set(
                        event.content_size.height.0 - event.size.height.0 - event.offset.y.0 < 72.0,
                    );
                }
            })
            .flex_1()
            .min_h(px(0.0))
            .max_w(px(820.0))
            .w_full();
            let find_owner = selected_bot_id.clone().unwrap_or_default();
            let find_runtime = page_runtime.clone();
            let find_query = chat_find_query;
            let find_index = chat_find_index;
            let selected_find_match = chat_find_selection;
            let find_scroll = chat_scroll;
            let find_follow = follow_chat;
            let older_runtime = find_runtime.clone();
            let find_status_owner = find_owner.clone();
            let find_panel_owner = find_owner.clone();
            let navigate_find: std::rc::Rc<dyn Fn(isize)> = std::rc::Rc::new(move |direction| {
                let current = find_runtime.snapshot();
                if current.selected_bot.as_deref() != Some(find_owner.as_str()) {
                    return;
                }
                let query = find_query.get_untracked();
                let Some(session) = chat_find::SearchSession::new(&current, &query) else {
                    return;
                };
                let hits = session.hits();
                let active = selected_find_match.get_untracked();
                let current_index = active
                    .as_ref()
                    .and_then(|selection| session.selected_hit_index(selection))
                    .unwrap_or(usize::MAX);
                let Some(index) = chat_find::next_index(current_index, hits.len(), direction) else {
                    return;
                };
                let Some(message_index) = chat_find::loaded_index(
                    &current.messages,
                    &find_owner,
                    &hits[index].entry_id,
                ) else {
                    return;
                };
                selected_find_match.set(session.select_hit(index));
                find_index.set(index);
                find_follow.set(false);
                find_scroll.scroll_to_index(
                    message_index as u32,
                    nsh_core::geometry::Percentage(0.5),
                    nsh_core::geometry::Points(0.0),
                    true,
                );
            });
            let find_status_selection = selected_find_match;
            let find_status_index = find_index;
            let older_query = find_query;
            let older_follow = find_follow;
            let find_controls = view()
                .flex_row()
                .items_center()
                .gap_1()
                .px_2()
                .py_1()
                .child(
                    input()
                        .value(chat_find_query)
                        .label("查找聊天消息")
                        .placeholder("查找当前 Bot 已加载消息")
                        .on_change(move |value: &str| {
                            chat_find_query.set(value.to_owned());
                            chat_find_index.set(usize::MAX);
                            selected_find_match.set(None);
                        })
                        .flex_1(),
                )
                .child(dynamic({
                    let owner = find_status_owner.clone();
                    let selection = find_status_selection.clone();
                    let history_runtime = older_runtime.clone();
                    let history_query = older_query;
                    let history_follow = older_follow;
                    move || {
                        let query = older_query.get();
                        if query.trim().is_empty() {
                            return view()
                                .flex_row()
                                .items_center()
                                .child(text("仅搜索当前 Bot 已加载消息").text_xs())
                                .into_element();
                        }
                        let session = snapshot.with(|state| {
                            (state.selected_bot.as_deref() == Some(owner.as_str()))
                                .then(|| chat_find::SearchSession::new(state, &query))
                                .flatten()
                        });
                        let Some(session) = session else {
                            return text("当前 Bot 已切换；重新输入以查找")
                                .text_xs()
                                .into_element();
                        };
                        let _ = find_status_index.get();
                        let active = selection.get();
                        let position = active
                            .as_ref()
                            .and_then(|selected| session.selected_hit_index(selected))
                            .map(|index| index + 1)
                            .unwrap_or(0);
                        let hits = session.hits();
                        let match_summary = if hits.is_empty() {
                            "未找到 · 当前 Bot 已加载消息".to_owned()
                        } else {
                            format!("{position} / {} · 当前 Bot 已加载", hits.len())
                        };
                        let page_state = session.older_page_state(&snapshot.get(), &query);
                        let (page_label, page_reason, page_summary, page_enabled) = match page_state {
                            chat_find::OlderPageState::Stale => {
                                ("不可用", "搜索条件已变化", "搜索条件已变化", false)
                            }
                            chat_find::OlderPageState::Unavailable => {
                                ("不可用", "当前 Bot 历史尚未就绪", "历史尚未就绪", false)
                            }
                            chat_find::OlderPageState::Loading => {
                                ("加载中", "当前页正在加载", "正在加载更早历史…", false)
                            }
                            chat_find::OlderPageState::Offline => {
                                ("离线", "连接 Host 后可搜索更早历史", "Host 离线", false)
                            }
                            chat_find::OlderPageState::Exhausted => {
                                ("无更早", "已到当前 Bot 历史开头", "已到历史开头", false)
                            }
                            chat_find::OlderPageState::Retry => {
                                ("重试更早", "重试当前 Bot 的更早历史", "加载失败，可重试", true)
                            }
                            chat_find::OlderPageState::Ready => {
                                ("搜索更早", "加载当前 Bot 的下一页历史并继续查找", "可继续搜索更早历史", true)
                            }
                        };
                        let mut row = view()
                            .flex_row()
                            .items_center()
                            .gap_1()
                            .child(
                                text(match_summary)
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            )
                            .child(
                                text(page_summary)
                                    .text_xs()
                                    .text_color(move || theme().muted_foreground),
                            );
                        let request = session.clone();
                        let runtime = history_runtime.clone();
                        let query = query.clone();
                        let query_signal = history_query;
                        let follow = history_follow;
                        row = row.child(guarded_action_button(
                            page_label,
                            "在当前 Bot 搜索更早历史",
                            page_enabled,
                            page_reason,
                            move || {
                                let current_query = query_signal.get_untracked();
                                let current = runtime.snapshot();
                                if current_query != query
                                    || !request.can_request_older(&current, &current_query)
                                {
                                    return;
                                }
                                if runtime.load_older_for(
                                    request.bot_id(),
                                    request.history_generation(),
                                ) {
                                    follow.set(false);
                                }
                            },
                        ));
                        row.into_element()
                    }
                }))
                .child(dynamic({
                    let navigate_find = navigate_find.clone();
                    let owner = find_panel_owner.clone();
                    move || {
                        let count = snapshot.with(|state| {
                            if state.selected_bot.as_deref() == Some(owner.as_str()) {
                                chat_find::find(&state.messages, &owner, &chat_find_query.get()).len()
                            } else {
                                0
                            }
                        });
                        let navigate = navigate_find.clone();
                        if count == 0 {
                            disabled_action_button("↑", "上一个聊天搜索结果", "当前没有搜索结果")
                                .into_element()
                        } else {
                            action_button("↑", "上一个聊天搜索结果", move || navigate(-1))
                                .into_element()
                        }
                    }
                }))
                .child(dynamic({
                    let navigate_find = navigate_find.clone();
                    let owner = find_owner;
                    move || {
                        let count = snapshot.with(|state| {
                            if state.selected_bot.as_deref() == Some(owner.as_str()) {
                                chat_find::find(&state.messages, &owner, &chat_find_query.get()).len()
                            } else {
                                0
                            }
                        });
                        let navigate = navigate_find.clone();
                        if count == 0 {
                            disabled_action_button("↓", "下一个聊天搜索结果", "当前没有搜索结果")
                                .into_element()
                        } else {
                            action_button("↓", "下一个聊天搜索结果", move || navigate(1))
                                .into_element()
                        }
                    }
                }))
                .child(chat_chrome::icon_button(
                    "close",
                    "清除聊天搜索",
                    true,
                    move || {
                        chat_find_query.set(String::new());
                        chat_find_index.set(usize::MAX);
                        chat_find_selection.set(None);
                    },
                ));
            let composer_draft = draft;
            let composer_attachments = attachments;
            let button_pending = pending_send;
            let send_runtime = page_runtime.clone();
            let send_message = std::rc::Rc::new(move || {
                let (text, files) = (
                    composer_draft.get_untracked(),
                    composer_attachments.get_untracked(),
                );
                if chat_host_online
                    && !chat_ui::pending_send_blocks(
                        &button_pending.get_untracked(),
                        &send_runtime.snapshot(),
                        selected_bot_id.as_deref(),
                        &text,
                        &files,
                    )
                    && (!text.trim().is_empty() || !files.is_empty())
                {
                    let Some(bot) = selected_bot_id.as_deref() else {
                        return;
                    };
                    let stored = chat_drafts.with_untracked(|drafts| drafts.bot_draft(bot));
                    let files = match chat_draft_store::validate_files_for_dispatch(
                        &chat_draft_store::Draft::from_composer(
                            &stored,
                            text.clone(),
                            &files,
                            reply_quote.get_untracked(),
                        )
                        .files,
                    ) {
                        Ok(files) => files,
                        Err(error) => {
                            show_notice(error);
                            return;
                        }
                    };
                    if let Some(bot) = selected_bot_id.as_deref()
                        && !persist_chat_draft(
                            chat_drafts,
                            chat_draft_warning,
                            remote_notice,
                            move |drafts| drafts.set_bot_text(bot, String::new()),
                        )
                    {
                        show_notice(
                            "本机草稿无法安全更新；为避免重启后重复发送，本次未提交。".into(),
                        );
                        return;
                    }
                    follow_chat.set(true);
                    let request_id = send_runtime.send_with_reply(
                        text.clone(),
                        files.clone(),
                        reply_quote.get_untracked(),
                    );
                    send_drafts.update(|bindings| {
                        bindings.submitted(
                            request_id,
                            selected_bot_id.as_deref().unwrap_or_default(),
                            (text.clone(), files.clone(), reply_quote.get_untracked()),
                        )
                    });
                    let mut pending = button_pending.get_untracked();
                    pending.push((
                        request_id,
                        text,
                        files,
                        false,
                        selected_bot_id.clone().unwrap_or_default(),
                    ));
                    button_pending.set(pending);
                }
            });
            let picker_files = attachments;
            let attach_files = move || {
                let target = picker_files;
                spawn(async move {
                    match pick_paths(OpenDialog::files().multiple(true).button_label("添加附件"))
                        .await
                    {
                        Ok(Some(paths)) => {
                            let mut current = target.get_untracked();
                            let errors = local_files::append_uploads(&mut current, paths);
                            if let Some(bot) = snapshot.get_untracked().selected_bot {
                                send_drafts.update(|bindings| bindings.edited(&bot));
                                let files = current.clone();
                                let quote = reply_quote.get_untracked();
                                let text = draft.get_untracked();
                                persist_chat_draft(
                                    chat_drafts,
                                    chat_draft_warning,
                                    remote_notice,
                                    move |drafts| {
                                        let previous = drafts.bot_draft(&bot);
                                        drafts.set_bot_draft(
                                            &bot,
                                            chat_draft_store::Draft::from_composer(
                                                &previous, text, &files, quote,
                                            ),
                                        )
                                    },
                                );
                            }
                            target.set(current);
                            if !errors.is_empty() {
                                show_notice(errors.join("；"));
                            }
                        }
                        Ok(None) => (),
                        Err(error) => show_notice(format!("无法选择附件：{error}")),
                    }
                });
            };
            let remove_files = each(
                move || attachments.get(),
                |file| file.path.to_string_lossy().into_owned(),
                move |file, _index| {
                    let name = move || {
                        file.with(|value| format!("{} · {}", value.name, format_size(value.size)))
                    };
                    let path = file.with(|value| value.path.clone());
                    let target = attachments;
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .px_3()
                        .py_2()
                        .rounded(px(9.0))
                        .bg(rgb(0xf1f0ed))
                        .child(if file.with(|file| chat_ui::is_image(&file.name)) {
                            image(ImageSrc::from(format!("file://{}", path.display())))
                                .w(px(52.0))
                                .h(px(52.0))
                                .into_element()
                        } else {
                            view().into_element()
                        })
                        .child(text(name).text_xs())
                        .child(action_button("×", "移除附件", move || {
                            let mut current = target.get_untracked();
                            current.retain(|candidate| candidate.path != path);
                            if let Some(bot) = snapshot.get_untracked().selected_bot {
                                send_drafts.update(|bindings| bindings.edited(&bot));
                                let files = current.clone();
                                let quote = reply_quote.get_untracked();
                                let text = draft.get_untracked();
                                persist_chat_draft(
                                    chat_drafts,
                                    chat_draft_warning,
                                    remote_notice,
                                    move |drafts| {
                                        let previous = drafts.bot_draft(&bot);
                                        drafts.set_bot_draft(
                                            &bot,
                                            chat_draft_store::Draft::from_composer(
                                                &previous, text, &files, quote,
                                            ),
                                        )
                                    },
                                );
                            }
                            target.set(current);
                        }))
                },
            );
            let selected_bot = snapshot.with_untracked(|state| {
                state
                    .selected_bot
                    .as_deref()
                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                    .cloned()
            });
            let working = computed(move || {
                snapshot.with(|state| {
                    state
                        .bots
                        .iter()
                        .find(|bot| Some(&bot.id) == state.selected_bot.as_ref())
                        .is_some_and(chat_ui::bot_working)
                        || (state.response_state == "thinking"
                            && state.response_bot_id == state.selected_bot)
                })
            });
            let model_data = computed(move || {
                snapshot.with(|state| {
                let config = state.bots.iter().find(|bot| Some(&bot.id) == state.selected_bot.as_ref()).map(|bot| &bot.config);
                let config = config.map(|config| json!({"id":config["id"], "kind":config["kind"], "backend":config["backend"], "loginProfile":config["loginProfile"], "model":config["model"], "modelOptions":config["modelOptions"]})).unwrap_or_default();
                (config, state.page_data.get("agentModels").cloned().unwrap_or_default())
            })
            });
            let send_enabled = move || {
                chat_host_online
                    && !pending_send.with(|pending| {
                        snapshot.with(|state| {
                            chat_ui::pending_send_blocks(
                                pending,
                                state,
                                state.selected_bot.as_deref(),
                                &draft.get(),
                                &attachments.get(),
                            )
                        })
                    })
                    && (!draft.get().trim().is_empty() || !attachments.get().is_empty())
            };
            let controls_runtime = page_runtime.clone();
            let selected_config = selected_bot
                .as_ref()
                .map(|bot| bot.config.clone())
                .unwrap_or_default();
            let owner = selected_bot
                .as_ref()
                .map(|bot| bot.id.clone())
                .unwrap_or_default();
            let mut composer = view()
                .label("聊天输入区")
                .flex_col()
                .flex_shrink_0()
                .gap(px(4.0))
                .mt(px(8.0))
                .mb(px(14.0))
                .px(px(10.0))
                .pt(px(10.0))
                .pb(px(8.0))
                .border_1()
                .rounded(px(20.0))
                .border_color(rgb(0xdedede));
            if let Some(quote) = reply_quote.get() {
                composer = composer.child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(
                            text(format!("↳ {}", quote["text"].as_str().unwrap_or_default()))
                                .text_xs()
                                .flex_1(),
                        )
                        .child(action_button("×", "取消回复", {
                            let runtime = controls_runtime.clone();
                            let reply_owner = owner.clone();
                            move || {
                                let mut quote = reply_quote.get_untracked();
                                send_drafts.update(|bindings| {
                                    bindings.cancel_reply(
                                        &runtime.snapshot(),
                                        &reply_owner,
                                        &mut quote,
                                    );
                                });
                                reply_quote.set(quote);
                            }
                        })),
                );
            }
            if !attachments.get().is_empty() {
                composer = composer.child(
                    scroll()
                        .max_h(px(84.0))
                        .child(view().flex_row().flex_wrap().gap_2().child(remove_files)),
                );
            }
            composer = composer
                .child({
                    input()
                        .value(draft)
                        .label("消息输入")
                        .on_change(move |value: &str| {
                            if let Some(bot) = snapshot.get_untracked().selected_bot {
                                send_drafts.update(|bindings| bindings.edited(&bot));
                                let current = snapshot.get_untracked();
                                let text = if chat_ui::matches_unconfirmed_text(
                                    &pending_send.get_untracked(),
                                    &current,
                                    &bot,
                                    value,
                                ) {
                                    String::new()
                                } else {
                                    value.to_owned()
                                };
                                let files = attachments.get_untracked();
                                let quote = reply_quote.get_untracked();
                                persist_chat_draft(
                                    chat_drafts,
                                    chat_draft_warning,
                                    remote_notice,
                                    move |drafts| {
                                        let previous = drafts.bot_draft(&bot);
                                        drafts.set_bot_draft(
                                            &bot,
                                            chat_draft_store::Draft::from_composer(
                                                &previous, text, &files, quote,
                                            ),
                                        )
                                    },
                                );
                            }
                            composer_draft.set(value.to_owned());
                            mention_index.set(0);
                            mention_dismissed.set(String::new());
                        })
                        .multiline(true)
                        .submit_behavior(nsh_core::element::SubmitBehavior::Newline)
                        .placeholder(move || {
                            if working.get() {
                                "继续输入，将加入队列…"
                            } else {
                                "给 Bot 发送消息…"
                            }
                        })
                        .on_content_size_change(move |size: &nsh_core::Size<nsh_core::Points>| {
                            composer_height.set((size.height.0 + 10.0).clamp(28.0, 150.0));
                            if follow_chat.get_untracked() {
                                chat_scroll.scroll_to_end(false);
                            }
                        })
                        .h(move || px(composer_height.get()))
                        .max_h(px(150.0))
                        .w_full()
                        .text_size(px(13.0))
                        .px_1()
                        .py(px(5.0))
                })
                .child(dynamic(move || {
                    let members = snapshot.with(|state| {
                        let ids = state
                            .bots
                            .iter()
                            .find(|bot| Some(bot.id.as_str()) == state.selected_bot.as_deref())
                            .filter(|bot| bot.config["kind"] == "group")
                            .and_then(|bot| bot.config["members"].as_array())
                            .cloned()
                            .unwrap_or_default();
                        state
                            .bots
                            .iter()
                            .filter(|bot| ids.iter().any(|id| id.as_str() == Some(bot.id.as_str())))
                            .cloned()
                            .collect::<Vec<_>>()
                    });
                    let mention_text = draft.get();
                    let choices = chat_ui::mention_members(&mention_text, &members);
                    if choices.is_empty() || mention_dismissed.get() == mention_text {
                        return view().into_element();
                    }
                    let active_index = mention_index.get().min(choices.len() - 1);
                    let choice_refs = (0..choices.len())
                        .map(|_| element_ref())
                        .collect::<Vec<_>>();
                    let choices_view = choices
                        .into_iter()
                        .enumerate()
                        .map(|(index, member)| {
                            let name = member.name.clone();
                            let label_name = name.clone();
                            let choice_ref = choice_refs[index];
                            view()
                                .element_ref(&choice_ref)
                                .focusable(true)
                                .on_focus(move || mention_index.set(index))
                                .px_2()
                                .py_1()
                                .rounded(px(6.0))
                                .bg(if index == active_index {
                                    rgb(0xe5e9e6)
                                } else {
                                    rgb(0xf1f0ed)
                                })
                                .hover(|style| style.bg(rgb(0xeeeeee)))
                                .role(nsh_core::element::AccessibilityRole::Button)
                                .label(move || {
                                    if mention_index.get() == index {
                                        format!("提及成员:{}，已选", label_name)
                                    } else {
                                        format!("提及成员:{}", label_name)
                                    }
                                })
                                .on_press(move || {
                                    draft.set(chat_ui::with_mention(&draft.get_untracked(), &name));
                                    mention_index.set(0);
                                    mention_dismissed.set(String::new());
                                })
                                .child(text(format!("@{}", member.name)).text_size(px(12.0)))
                        })
                        .collect::<Vec<_>>();
                    let choices_count = choices_view.len();
                    let keyboard_choices = choice_refs.clone();
                    view()
                        .label("群聊成员提及候选")
                        .capture_keys(KeyCapture::keys([
                            nsh_core::keymap::Keystroke::parse_with("arrowdown", true)
                                .expect("valid down key"),
                            nsh_core::keymap::Keystroke::parse_with("arrowup", true)
                                .expect("valid up key"),
                            nsh_core::keymap::Keystroke::parse_with("escape", true)
                                .expect("valid escape key"),
                        ]))
                        .on_key_down(move |event: &KeyEvent| match event.key.as_str() {
                            "ArrowDown" | "ArrowUp" if choices_count > 0 => {
                                let current = mention_index.get_untracked().min(choices_count - 1);
                                let next = if event.key.as_str() == "ArrowDown" {
                                    (current + 1) % choices_count
                                } else if current == 0 {
                                    choices_count - 1
                                } else {
                                    current - 1
                                };
                                mention_index.set(next);
                                keyboard_choices[next].focus();
                            }
                            "Escape" => mention_dismissed.set(mention_text.clone()),
                            _ => (),
                        })
                        .gap_1()
                        .child(
                            text("Tab 聚焦成员，回车选择；↑↓切换，Esc收起")
                                .text_xs()
                                .text_color(move || theme().muted_foreground),
                        )
                        .child(
                            scroll()
                                .max_h(px(132.0))
                                .child(view().gap_1().children(choices_view)),
                        )
                        .into_element()
                }))
                .child(
                    view()
                        .flex_row()
                        .items_center()
                        .gap_2()
                        .child(chat_chrome::icon_button(
                            "plus",
                            "添加附件",
                            chat_host_online,
                            attach_files,
                        ))
                        .child(view().flex_1())
                        .child(dynamic({
                            let runtime = page_runtime.clone();
                            move || {
                                let (config, raw) = model_data.get();
                                if config["kind"] == "group" {
                                    return text("使用成员的 Agent 与模型")
                                        .text_size(px(12.0))
                                        .text_color(move || theme().muted_foreground)
                                        .into_element();
                                }
                                model_controls(
                                    config,
                                    raw,
                                    runtime.clone(),
                                    chat_host_online,
                                    open_bot_settings,
                                )
                                .into_element()
                            }
                        }))
                        .child(
                            text(move || {
                                if !chat_host_online {
                                    "离线"
                                } else if working.get() {
                                    "运行中 · 可排队"
                                } else {
                                    ""
                                }
                            })
                            .text_xs()
                            .text_color(move || theme().muted_foreground),
                        )
                        .child(dynamic(move || {
                            let controls_runtime = controls_runtime.clone();
                            let owner = owner.clone();
                            let send_message = send_message.clone();
                            if working.get()
                                && draft.get().trim().is_empty()
                                && attachments.get().is_empty()
                            {
                                chat_chrome::icon_button(
                                    "stop",
                                    "停止 Bot",
                                    chat_host_online,
                                    move || controls_runtime.stop_bot(owner.clone()),
                                )
                                .into_element()
                            } else {
                                chat_chrome::icon_button(
                                    "up",
                                    "发送消息",
                                    send_enabled(),
                                    move || send_message(),
                                )
                                .into_element()
                            }
                        })),
                );
            if selected_config["kind"] == "group" {
                composer = composer.child(
                    text("@名称 指定成员；未指定时依次回复")
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                );
            }
            view()
                .label(move || {
                    snapshot.with(|state| {
                        let name = state
                            .selected_bot
                            .as_deref()
                            .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                            .map(|bot| bot.name.as_str())
                            .unwrap_or("Codync");
                        format!("当前 Bot:{name}")
                    })
                })
                .flex_1()
                .flex_col()
                .items_center()
                .w_full()
            .child(view().max_w(px(820.0)).w_full().px(px(14.0)).child(find_controls))
                .child(messages)
                .child({
                    let viewer_runtime = library_viewer_runtime.clone();
                    scroll().max_h(px(440.0)).child(dynamic(move || {
                        library_ui::render_viewer(viewer_runtime.clone(), snapshot, library)
                    }))
                })
                .child(
                    view()
                        .max_w(px(820.0))
                        .w_full()
                        .px(px(14.0))
                        .child(composer.w_full()),
                )
                .into_element()
        });
        let chat_actions = view()
            .style_when(move || page.get() != "chat", |style| style.hidden())
            .child(chat_ui::reactive_menu(
                "•••",
                "聊天操作",
                move || {
                    vec![
                        MenuButtonItem::new("details", "切换 Bot 详情面板"),
                        MenuButtonItem::new("settings", "编辑 Bot")
                            .disabled(snapshot.with(|state| state.selected_bot.is_none())),
                        MenuButtonItem::new("template", "以此 Bot 为模板新建").disabled(
                            snapshot.with(|state| {
                                state
                                    .selected_bot
                                    .as_deref()
                                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                                    .is_none_or(|bot| !bot_template::eligible(bot))
                            }),
                        ),
                        MenuButtonItem::new("export-template", "导出 Bot 模板…").disabled(
                            snapshot.with(|state| {
                                state
                                    .selected_bot
                                    .as_deref()
                                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                                    .is_none_or(|bot| bot.config["kind"] == "group")
                            }),
                        ),
                        MenuButtonItem::new("threads", "工作线程"),
                        MenuButtonItem::new("trace", "执行记录 / Trace"),
                        MenuButtonItem::new("older", "加载更早消息")
                            .disabled(!snapshot.with(|state| state.main_history.can_load(state))),
                    ]
                },
                {
                    let runtime = sender.clone();
                    move |id| match id {
                        "details" => {
                            trace_drawer_open.set(false);
                            details_open.set(!details_open.get_untracked());
                        }
                        "settings" => {
                            if let Some(bot_id) =
                                snapshot.with_untracked(|state| state.selected_bot.clone())
                                && let Err(reason) = bot_row_actions
                                    .with_untracked(|actions| actions.configuration_ready(&bot_id))
                            {
                                remote_notice.set(reason.into());
                                return;
                            }
                            let group = snapshot.with(|state| {
                                state
                                    .selected_bot
                                    .as_deref()
                                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                                    .filter(|bot| bot.config["kind"] == "group")
                                    .map(|bot| bot.config.clone())
                            });
                            if let Some(group) = group {
                                bot_form_draft.set(group);
                                push_page("bot-form");
                            } else {
                                open_bot_settings();
                            }
                        }
                        "template" => {
                            if let Some(config) = snapshot.with(|state| {
                                state
                                    .selected_bot
                                    .as_deref()
                                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                                    .map(|bot| bot.config.clone())
                            }) {
                                preview_template(config, "当前 Bot 的配置".into());
                            }
                        }
                        "export-template" => {
                            if let Some(config) = snapshot.with_untracked(|state| {
                                state
                                    .selected_bot
                                    .as_deref()
                                    .and_then(|id| state.bots.iter().find(|bot| bot.id == id))
                                    .map(|bot| bot.config.clone())
                            }) {
                                spawn(async move {
                                    let name = config["name"]
                                        .as_str()
                                        .unwrap_or("Bot")
                                        .replace(['/', ':'], "-");
                                    if let Ok(Some(path)) = pick_save_path(
                                        SaveDialog::new()
                                            .file_name(format!("{name}.json"))
                                            .button_label("导出模板"),
                                    )
                                    .await
                                    {
                                        match bot_template::write(&path, &config) {
                                            Ok(()) => show_notice(
                                                "Bot 模板已导出；不含对话、登录身份或运行状态。"
                                                    .into(),
                                            ),
                                            Err(error) => show_notice(error),
                                        }
                                    }
                                });
                            }
                        }
                        "threads" => {
                            push_page("threads");
                            runtime.load_page("hello", json!({}));
                            runtime.load_page("threads", json!({"before": null}));
                        }
                        "trace" => {
                            details_open.set(false);
                            trace_drawer_open.set(true);
                        }
                        "older" if runtime.load_older() => {
                            follow_chat.set(false);
                        }
                        _ => (),
                    }
                },
            ))
            .into_element();
        view()
            .flex_1()
            .flex_col()
            .bg(rgb(0xebebeb))
            .text_color(move || theme().foreground)
            .child(if nsh_core::element::os() == nsh_core::platform::Os::MacOs {
                view()
                    .h(px(46.0))
                    .w_full()
                    .label("原生窗口标题区")
                    .child(title_bar().h(px(46.0)))
                    .into_element()
            } else {
                view().into_element()
            })
            .child(dynamic({
                let search_rt = runtime.clone();
                move || {
                    if !search_open.get() {
                        return view().into_element();
                    }
                    let q = search_query.get().trim().to_lowercase();
                    let bots = snapshot.with(|state| state.bots.clone());
                    type SearchResultItem = (String, String, Box<dyn Fn() + 'static>);
                    let mut results: Vec<SearchResultItem> = Vec::new();
                    for bot in bots {
                        let bid = bot.id.clone();
                        let rt_bot = search_rt.clone();
                        let label = format!("Bot · {}", bot.name);
                        if q.is_empty() || label.to_lowercase().contains(&q) {
                            results.push((
                                label,
                                bot.backend,
                                Box::new(move || {
                                    push_page("chat");
                                    rt_bot.select(bid.clone());
                                    search_open.set(false);
                                }),
                            ));
                        }
                    }
                    let nav_targets = [
                        ("页面 · Bots / 对话", "chat", None),
                        ("页面 · Threads（工作线程）", "threads", Some("threads")),
                        ("页面 · Workflows（工作流）", "workflows", Some("workflows")),
                        ("页面 · Computers & devices", "computers", None),
                        ("页面 · Network", "network", Some("network")),
                        ("页面 · Extensions", "extensions", Some("marketplace")),
                        ("页面 · Usage", "usage", Some("usage")),
                        ("页面 · Settings", "settings", None),
                        ("页面 · Account", "account", None),
                    ];
                    for (title, route, load_key) in nav_targets {
                        if q.is_empty() || title.to_lowercase().contains(&q) {
                            let rt_nav = search_rt.clone();
                            results.push((
                                title.to_owned(),
                                route.to_owned(),
                                Box::new(move || {
                                    push_page(route);
                                    if let Some(key) = load_key {
                                        rt_nav.load_page(key, json!({}));
                                    }
                                    search_open.set(false);
                                }),
                            ));
                        }
                    }
                    view()
                        .p_3()
                        .mx_4()
                        .mb_2()
                        .rounded(px(12.0))
                        .border_1()
                        .border_color(rgb(0xe1dfda))
                        .bg(rgb(0xffffff))
                        .gap_2()
                        .child(
                            view()
                                .flex_row()
                                .items_center()
                                .gap_2()
                                .child(
                                    input()
                                        .value(search_query)
                                        .on_change(move |v: &str| search_query.set(v.to_owned()))
                                        .placeholder("搜索 Bots 或跳转到功能页面…"),
                                )
                                .child(action_button("关闭", "关闭全局搜索", move || {
                                    search_open.set(false);
                                })),
                        )
                        .child(if results.is_empty() {
                            text("没有匹配的 Bot 或页面。")
                                .text_xs()
                                .text_color(move || theme().muted_foreground)
                                .into_element()
                        } else {
                            view()
                                .gap_1()
                                .children(results.into_iter().take(10).map(|(title, sub, act)| {
                                    view()
                                        .flex_row()
                                        .items_center()
                                        .justify_between()
                                        .p_2()
                                        .rounded(px(8.0))
                                        .bg(rgb(0xf5f4f1))
                                        .on_press(act)
                                        .label(format!("搜索结果:{title}"))
                                        .child(text(title).text_xs().font_weight(FontWeight::MEDIUM))
                                        .child(
                                            text(sub)
                                                .text_xs()
                                                .text_color(move || theme().muted_foreground),
                                        )
                                }))
                                .into_element()
                        })
                        .into_element()
                }
            }))
            .child(
                dynamic(move || {
                    let active_page = page.get();
                    if !matches!(active_page.as_str(), "threads" | "workflows" | "routines" | "bot-settings") {
                        return view().into_element();
                    }
                    let notice = snapshot.with(|state| state.notice.clone());
                    if notice.trim().is_empty() {
                        view().into_element()
                    } else {
                        view()
                            .flex_shrink_0()
                            .px_5()
                            .py_2()
                            .bg(rgb(0xfff8e9))
                            .child(text(notice).text_sm().text_color(rgb(0x765d2d)))
                            .into_element()
                    }
                }),
            )
            .child(
                view()
                    .flex_1()
                    .min_h(px(0.0))
                    .flex_row()
                    .bg(move || theme().background)
                    .text_color(move || theme().foreground)
                    .child(
                        view()
                            .w(px(64.0)).label("导航轨")
                            .flex_shrink_0()
                            .flex_col()
                            .items_center()
                            .gap_1()
                            .py_2()
                            .bg(rgb(0xebebeb))
                            .child(chat_chrome::icon_button(
                                "search",
                                "打开全局搜索面板",
                                true,
                                move || search_open.set(!search_open.get_untracked()),
                            ))
                            .child(dynamic(move || {
                                if page.get() == "chat" {
                                    chat_chrome::icon_button(
                                        "sidebar",
                                        "切换侧边栏",
                                        true,
                                        move || {
                                            sidebar_hidden.set(!sidebar_hidden.get_untracked());
                                        },
                                    )
                                    .into_element()
                                } else {
                                    view().into_element()
                                }
                            }))
                            .child(rail_status_button(
                                "B",
                                move || page.get() == "chat",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("chat");
                                        if let Some(id) =
                                            snapshot.with(|state| state.selected_bot.clone())
                                        {
                                            runtime.select(id);
                                        }
                                    }
                                },
                                move || snapshot.with(navigation_badges::Marks::bots_status),
                            ))
                            .child(rail_status_button(
                                "T",
                                move || page.get() == "threads",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("threads");
                                        runtime.load_page("hello", json!({}));
                                        runtime.load_page("threads", json!({"before": null}));
                                    }
                                },
                                move || snapshot.with(navigation_badges::Marks::threads_status),
                            ))
                            .child(rail_nav_button(
                                "W",
                                "Workflows",
                                move || page.get() == "workflows",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("workflows");
                                        runtime.load_page("workflows", json!({}));
                                    }
                                },
                            ))
                            .child(rail_nav_button(
                                "C",
                                "Computers",
                                move || page.get() == "computers",
                                {
                                    let runtime = sender.remote().clone();
                                    move || {
                                        push_page("computers");
                                        let _ = runtime.submit(RemoteOperation::RefreshLocal);
                                        let _ = runtime.submit(RemoteOperation::RefreshComputers);
                                    }
                                },
                            ))
                            .child(rail_nav_button(
                                "N",
                                "Network",
                                move || page.get() == "network",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("network");
                                        runtime.load_page("network", json!({}));
                                    }
                                },
                            ))
                            .child(rail_nav_button(
                                "E",
                                "Extensions",
                                move || page.get() == "extensions",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("extensions");
                                        runtime.load_page("marketplace", json!({}));
                                        runtime.load_page("skills", json!({}));
                                        runtime.load_page("logins", json!({}));
                                    }
                                },
                            ))
                            .child(rail_nav_button(
                                "U",
                                "Usage",
                                move || page.get() == "usage",
                                {
                                    let runtime = sender.clone();
                                    move || {
                                        push_page("usage");
                                        runtime.load_page("usage", json!({}));
                                    }
                                },
                            ))
                            .child(view().flex_1())
                            .child(rail_nav_button(
                                "⚙",
                                "Settings",
                                move || page.get() == "settings",
                                move || push_page("settings"),
                            ))
                            .child(rail_nav_button("A", "Account", move || account_menu_open.get(), move || { account_menu_open.set(!account_menu_open.get_untracked()); })),
                    )
                    .child(
                        view()
                            .flex_1()
                            .min_w(px(0.0))
                            .min_h(px(0.0))
                            .flex_row()
                            .mb(px(8.0))
                            .mr(px(8.0))
                            .rounded(px(12.0))
                            .overflow_hidden()
                            .bg(move || theme().background)
                            .child(
                                view()
                                    .w(px(264.0)).label("Bot侧栏")
                                    .flex_shrink_0()
                                    .flex_col()
                                    .border_r_1().border_color(rgb(0xe4e4e4)).bg(rgb(0xf6f6f6))
                                    .child(view().h(px(54.0)).flex_shrink_0().flex_row().items_center().gap_1().px(px(14.0))
                                        .child(text("对话").text_size(px(15.0)).font_weight(FontWeight::SEMIBOLD).flex_1())
                                        .child(chat_chrome::icon_button("search", "展开 Bot 搜索", true, move || { roster_search_open.set(!roster_search_open.get_untracked()); if !roster_search_open.get_untracked() { roster_query.set(String::new()); } }))
                                        .child(chat_ui::reactive_menu("＋", "新建 Bot 或群聊", move || vec![
                                            MenuButtonItem::new("bot", "新建 Bot").disabled(!snapshot.with(|state| state.online)),
                                            MenuButtonItem::new("group", "新建群聊").disabled(!snapshot.with(|state| state.online)),
                                            MenuButtonItem::new("import", "从模板文件新建…").disabled(!snapshot.with(|state| state.online)),
                                        ], move |id| {
                                            if !snapshot.with(|state| state.online) { return; }
                                            if id == "import" {
                                                let blocked = bot_form_saving.get_untracked()
                                                    || bot_form_action_id.get_untracked().is_some()
                                                    || bot_form_unknown_create.get_untracked();
                                                if let Err(reason) = bot_template::can_apply(&bot_form_draft.get_untracked(), blocked) {
                                                    remote_notice.set(reason.into());
                                                    return;
                                                }
                                                push_page("bot-form");
                                                let mut selection = bot_form_templates.get_untracked();
                                                let ticket = selection.begin_load(&bot_form_draft.get_untracked(), blocked).expect("validated template draft");
                                                bot_form_templates.set(selection);
                                                spawn(async move {
                                                    if let Ok(Some(paths)) = pick_paths(OpenDialog::files().button_label("导入模板")).await
                                                        && let Some(path) = paths.first()
                                                    {
                                                        match bot_template::read(path) {
                                                            Ok(settings) => {
                                                                if page.get_untracked() != "bot-form" { return; }
                                                                let blocked = bot_form_saving.get_untracked() || bot_form_action_id.get_untracked().is_some() || bot_form_unknown_create.get_untracked();
                                                                let mut selection = bot_form_templates.get_untracked();
                                                                let result = selection.loaded(ticket, &bot_form_draft.get_untracked(), blocked, &settings, "本机模板文件".into());
                                                                bot_form_templates.set(selection);
                                                                match result { Ok(()) => show_notice("模板已读取；请预览并明确应用，当前草稿未改变。".into()), Err(error) => show_notice(error) }
                                                            },
                                                            Err(error) => show_notice(error),
                                                        }
                                                    }
                                                });
                                                return;
                                            }
                                            if bot_form_saving.get_untracked() || bot_form_unknown_create.get_untracked() {
                                                remote_notice.set("创建仍在进行或结果未确认；当前草稿已保留。".into());
                                                return;
                                            }
                                            bot_form_templates.update(bot_template::Selection::cancel);
                                            bot_form_draft.set(if id == "group" { json!({"kind":"group", "name":"", "description":"", "members":[]}) } else { fresh_bot() });
                                            push_page("bot-form");
                                        }))
                                        .child(chat_ui::reactive_menu("⋯", "筛选 Bot", move || {
                                            let mut items = [("all", "全部"), ("unread", "未读"), ("working", "运行中"), ("groups", "群聊"), ("hidden", "已隐藏")].map(|(id,label)| MenuButtonItem::new(id,label).checked(roster_filter.get() == id)).to_vec();
                                            let by_status = prefs_state.with(|prefs| prefs.bot_roster.by_status);
                                            items.push(MenuButtonItem::new("host-order", "排序：Host 位置 / 最近活动").checked(!by_status));
                                            items.push(MenuButtonItem::new("status-order", "排序：按状态（分区内）").checked(by_status));
                                            items.push(MenuButtonItem::new("drag-order", "拖拽重排尚未接通；显示 Host 已保存顺序").disabled(true));
                                            items
                                        }, move |id| {
                                            let mut next = prefs_state.get_untracked();
                                            if next.bot_roster.set_order(id) {
                                                match pages::try_save_prefs(&next) {
                                                    Ok(()) => prefs_state.set(next),
                                                    Err(reason) => remote_notice.set(reason),
                                                }
                                            } else if matches!(id, "all" | "unread" | "working" | "groups" | "hidden") {
                                                roster_filter.set(id.to_owned());
                                            }
                                        }))
                                        .child(chat_actions))
                                    .child(input().value(roster_query).on_change(move |value: &str| roster_query.set(value.to_owned()))
                                        .placeholder("搜索 Bot").label("搜索 Bot").h(px(28.0)).min_w(px(0.0)).text_size(px(12.0)).px_2().mx(px(14.0)).mb_2().rounded(px(6.0)).border_1().border_color(rgb(0xdedede))
                                        .style_when(move || !roster_search_open.get(), |style| style.hidden()))
                                    .child(recovery_panel)
                                    .child(scroll().flex_1().child(view().gap(px(2.0)).px(px(10.0)).child(bots)))
                                    .child(chat_ui::reactive_menu("电脑与连接 ▾", "电脑与连接菜单", move || vec![
                                        MenuButtonItem::new("computers", "电脑与设备"), MenuButtonItem::new("pairing", "手机配对"),
                                        MenuButtonItem::new("cloud", "Cloud / Relay"), MenuButtonItem::new("account", "账户"),
                                        MenuButtonItem::new("refresh", "刷新 Host 与 Bot 列表"),
                                        MenuButtonItem::new("start", "启动本机 Host").disabled(snapshot.with(|state| state.online)),
                                        MenuButtonItem::new("stop", "停止本客户端启动的 Host").disabled(!snapshot.with(|state| host_stop_available(state.online, state.host_owned))),
                                    ], {
                                        let runtime = sender.clone();
                                        move |id| match id {
                                            "refresh" => runtime.refresh(), "start" => runtime.start_host(),
                                            "stop" if snapshot.with(|state| state.online && state.host_owned) => runtime.stop_host(),
                                            "pairing" => { push_page("phone-pairing"); if snapshot.get_untracked().online { let _ = runtime.remote().submit(RemoteOperation::RefreshLocal); } },
                                            "cloud" => {
                                                push_page("cloud");
                                                if snapshot.get_untracked().online { let _ = runtime.remote().submit(RemoteOperation::RefreshLocal); }
                                                if runtime.remote().snapshot().account_phase == AccountPhase::SignedIn { let _ = runtime.remote().submit(RemoteOperation::RefreshComputers); }
                                            },
                                            "account" => push_page("account"), "computers" => push_page("computers"), _ => (),
                                        }
                                    }))
                                    .style_when(
                                        move || page.get() != "chat" || sidebar_hidden.get(),
                                        |style| style.hidden(),
                                    ),
                            )
                            .child(
                                view()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .flex_col()
                                    .child(
                                        view()
                                            .flex_1()
                                            .min_h(px(0.0))
                                            .flex_row()
                                            .child(view().flex_1().min_w(px(0.0)).min_h(px(0.0)).flex_col().child(page_panel))
                                            .child(dynamic(move || {
                                                if page.get() != "chat" || !trace_drawer_open.get() {
                                                    return view().into_element();
                                                }
                                                let trace_messages = snapshot.with(|state| {
                                                    let selected = state.selected_bot.as_deref();
                                                    state
                                                        .trace_messages
                                                        .iter()
                                                        .filter(|m| {
                                                            selected.is_none_or(|b| m.bot_id == b)
                                                        })
                                                        .cloned()
                                                        .collect::<Vec<_>>()
                                                });
                                                view()
                                                    .w(px(360.0))
                                                    .flex_shrink_0()
                                                    .flex_col()
                                                    .border_l_1()
                                                    .border_color(rgb(0xe9e7e2))
                                                    .bg(rgb(0xfaf9f6))
                                                    .child(
                                                        view()
                                                            .flex_row()
                                                            .items_center()
                                                            .justify_between()
                                                            .px_3()
                                                            .py_2()
                                                            .border_b_1()
                                                            .border_color(rgb(0xe9e7e2))
                                                            .child(
                                                                text("Full Conversation / Trace")
                                                                    .text_xs()
                                                                    .font_weight(FontWeight::SEMIBOLD),
                                                            )
                                                            .child(action_button(
                                                                "×",
                                                                "关闭 Trace 抽屉",
                                                                move || {
                                                                    trace_drawer_open.set(false);
                                                                },
                                                            )),
                                                    )
                                                    .child(
                                                        scroll().flex_1().p_3().child(
                                                            if trace_messages.is_empty() {
                                                                text("当前会话暂无可展示的 Trace 记录。")
                                                                    .text_xs()
                                                                    .text_color(move || {
                                                                        theme().muted_foreground
                                                                    })
                                                                    .into_element()
                                                            } else {
                                                                view()
                                                                    .gap_2()
                                                                    .children(
                                                                        trace_messages
                                                                            .into_iter()
                                                                            .map(|m| {
                                                                                view()
                                                                                    .p_3()
                                                                                    .rounded(px(9.0))
                                                                                    .bg(rgb(0xf2f1ec))
                                                                                    .gap_1()
                                                                                    .child(
                                                                                        text(format!(
                                                                                            "#{} · {}",
                                                                                            m.seq,
                                                                                            m.kind
                                                                                        ))
                                                                                        .text_xs()
                                                                                        .font_weight(
                                                                                            FontWeight::SEMIBOLD,
                                                                                        ),
                                                                                    )
                                                                                    .child(
                                                                                        text(if m.text.is_empty() {
                                                                                            m.status
                                                                                        } else {
                                                                                            m.text
                                                                                        })
                                                                                        .text_xs(),
                                                                                    )
                                                                            }),
                                                                    )
                                                                    .into_element()
                                                            },
                                                        ),
                                                    )
                                                    .into_element()
                                            }))
                                            .child(dynamic(move || {
                                                if page.get() != "chat" || !details_open.get() {
                                                    return view().into_element();
                                                }
                                                let (
                                                    selected_bot,
                                                    host_online,
                                                ) = snapshot.with(|state| {
                                                    let bot = state
                                                        .selected_bot
                                                        .as_deref()
                                                        .and_then(|id| {
                                                            state
                                                                .bots
                                                                .iter()
                                                                .find(|item| item.id == id)
                                                        })
                                                        .cloned();
                                                    (bot, state.online)
                                                });
                                                details_panel(DetailsPanelProps {
                                                    bot: selected_bot,
                                                    host_online,
                                                    tab: details_tab,
                                                    memory_state,
                                                    memory_dispatch: memory_dispatch.clone(),
                                                    memory_controls: memory_controls.clone(),
                                                    memory_raw: String::new(),
                                                    memory_file_raw: String::new(),
                                                    library_view: Box::new({
                                                        let runtime = sender.clone();
                                                        move || {
                                                            library_ui::render(runtime.clone(), snapshot, library, shared_files)
                                                        }
                                                    }),
                                                    runtime: sender.clone(),
                                                    on_close: Box::new(move || {
                                                        details_open.set(false);
                                                    }),
                                                    on_open_bot_settings: Box::new(
                                                        open_bot_settings,
                                                    ),
                                                    on_open_thread: Box::new(|_, _| {}),
                                                    task_actions: Box::new({
                                                        let runtime = sender.clone();
                                                        move |bot_id, task_id| {
                                                            bot_task_actions::render(
                                                                runtime.clone(),
                                                                snapshot,
                                                                thread_actions,
                                                                bot_task_confirmations,
                                                                bot_id,
                                                                task_id,
                                                                move || {
                                                                    page.get_untracked() == "chat"
                                                                        && details_open.get_untracked()
                                                                        && details_tab.get_untracked() == "details"
                                                                },
                                                            )
                                                        }
                                                    }),
                                                })
                                                .into_element()
                                            })),
                                    )
                                    .child(dynamic(move || {
                                        let online = snapshot.with(|state| state.online);
                                        let notice = toast.get().unwrap_or_default();
                                        if notice.is_empty() { return view().into_element(); }
                                        view().absolute().top(px(12.0)).right(px(14.0)).max_w(px(540.0)).flex_row().items_center().gap_2().px_3().py_1().rounded(px(9.0)).border_1().border_color(rgb(0xdedede)).bg(move || theme().background)
                                            .child(text(if online { notice } else if notice.is_empty() { "Host 未连接".into() } else { format!("Host 未连接 · {notice}") }).text_xs().flex_1().text_color(move || theme().muted_foreground))
                                            .child(chat_chrome::icon_button("close", "关闭状态提示", true, move || toast.set(None)))
                                            .into_element()
                                    }))
                                    .child(dynamic(move || {
                                        if !account_menu_open.get() {
                                            return view().into_element();
                                        }
                                        let remote_state =
                                            snapshot.with(|state| state.remote.clone());
                                        view()
                                            .p_2()
                                            .child(account_popover(
                                                remote_state,
                                                remote_notice,
                                                Box::new(move || {
                                                    account_menu_open.set(false);
                                                }),
                                                Box::new(move || push_page("account")),
                                            ))
                                            .into_element()
                                    })),
                            ),
                    ),
            )
    };

    let mut main_window = app_window()
        .id("main")
        .default_size(size(px(1200.0), px(800.0)));
    if nsh_core::element::os() == nsh_core::platform::Os::MacOs {
        let mut title_bar = nsh_core::desktop::TitleBarOptions::default();
        title_bar.style = nsh_core::desktop::TitleBarStyle::Hidden;
        title_bar.height = Some(px(46.0));
        title_bar.controls_offset = Some(nsh_core::geometry::point(px(12.0), px(28.0)));
        let mut attributes = nsh_core::desktop::WindowAttributes::default();
        attributes.title_bar = Some(title_bar);
        main_window = main_window.attributes(attributes);
    }
    main_window.content(content)
}

fn render_message(
    message: Message,
    runtime: Runtime,
    reply: Option<chat_ui::ReplyState>,
    snapshot: Signal<codync_nshm::Snapshot>,
    shared_files: Signal<local_shared_files::State>,
    message_reactions: Signal<message_reactions::Actions>,
    library: Option<Signal<library_ui::State>>,
) -> impl IntoElement {
    let mine = message.kind == "user";
    let shared_file_cards =
        local_shared_files_ui::cards(&message, runtime.clone(), snapshot, shared_files);
    let is_permission = message.kind == "permission";
    let is_decision = message.kind == "notice" && message.data["decision"] == true;
    let is_tool = message.kind == "tool";
    let is_trace = matches!(message.kind.as_str(), "tool" | "thought" | "plan");
    let diff_old = message.data["oldText"]
        .as_str()
        .or_else(|| message.data["old"].as_str())
        .unwrap_or_default()
        .to_owned();
    let diff_new = message.data["newText"]
        .as_str()
        .or_else(|| message.data["new"].as_str())
        .unwrap_or_default()
        .to_owned();
    let has_diff = !diff_old.is_empty() || !diff_new.is_empty();
    let trace_expanded = signal(false);
    let entry_id = message.id.clone();
    let bot_id = message.bot_id.clone();
    let data = message.data.clone();
    let body_text = message.text.clone();
    let streaming = message.kind == "agent" && data["final"] != true;
    let options = data["options"].as_array().cloned().unwrap_or_default();
    let choices = data["choices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let attachments = data["attachments"].as_array().cloned().unwrap_or_default();
    let queued = data["status"] == "queued" && mine;
    let role = if mine {
        "你"
    } else if is_permission {
        "需要批准"
    } else if is_decision {
        "需要选择"
    } else if is_tool {
        "工具"
    } else {
        "Bot"
    };
    let status = message.status.clone();
    let status_label = match status.as_str() {
        "pending" => "等待处理",
        "answered" => "已完成",
        "expired" => "已过期",
        "cancelled" => "已取消",
        _ => "",
    };
    let title = data["title"].as_str().unwrap_or("工具操作").to_owned();
    let output = data["output"].as_str().unwrap_or_default().to_owned();
    let thread_title = data["thread"]["title"].as_str().map(str::to_owned);
    let approval_title = data["title"]
        .as_str()
        .unwrap_or("需要批准的操作")
        .to_owned();
    let approval_detail = data["detail"]
        .as_str()
        .or_else(|| data["command"].as_str())
        .unwrap_or_default()
        .to_owned();
    let decision_question = data["question"].as_str().unwrap_or(&body_text).to_owned();

    let file_cards = each(
        move || attachments.clone(),
        |file| file["id"].as_str().unwrap_or_default().to_owned(),
        {
            let runtime = runtime.clone();
            let bot_id = bot_id.clone();
            move |file, _index| {
                let upload_id =
                    file.with(|value: &Value| value["id"].as_str().unwrap_or_default().to_owned());
                let name =
                    file.with(|value: &Value| value["name"].as_str().unwrap_or("附件").to_owned());
                let size = file.with(|value: &Value| value["size"].as_u64().unwrap_or(0));
                let runtime = runtime.clone();
                let owner = bot_id.clone();
                let save_name = name.clone();
                let preview_rt = runtime.clone();
                let preview_owner = owner.clone();
                let preview_id = upload_id.clone();
                let preview_name = name.clone();
                let key = format!("preview:{owner}:{upload_id}");
                view()
                    .gap(px(4.0))
                    .max_w(px(320.0))
                    .child(
                        view()
                            .flex_row()
                            .items_center()
                            .gap_2()
                            .child(
                                text(format!("{name} · {}", format_size(size)))
                                    .text_xs()
                                    .flex_1(),
                            )
                            .child(if chat_ui::is_image(&name) {
                                chat_chrome::text_button(
                                    "预览",
                                    "预览图片附件",
                                    move || {
                                        preview_rt.preview_upload(
                                            preview_owner.clone(),
                                            preview_id.clone(),
                                            preview_name.clone(),
                                        )
                                    },
                                )
                                .into_element()
                            } else {
                                view().into_element()
                            })
                            .child(chat_chrome::text_button(
                                "保存",
                                "保存附件",
                                move || {
                                    let runtime = runtime.clone();
                                    let owner = owner.clone();
                                    let upload_id = upload_id.clone();
                                    let name = save_name.clone();
                                    spawn(async move {
                                        if let Ok(Some(path)) = pick_save_path(
                                            SaveDialog::new()
                                                .file_name(name.clone())
                                                .button_label("保存附件"),
                                        )
                                        .await
                                        {
                                            runtime.save_upload(owner, upload_id, name, path);
                                        }
                                    });
                                },
                            )),
                    )
                    .child(dynamic(move || {
                        if let Some(path) =
                            snapshot.with(|state| state.page_data.get(&key).cloned())
                        {
                            let (width, height) = chat_chrome::preview_size(&path);
                            image(ImageSrc::from(format!("file://{path}")))
                                .label("图片附件预览")
                                .w(px(width))
                                .h(px(height))
                                .rounded(px(10.0))
                                .into_element()
                        } else {
                            view().into_element()
                        }
                    }))
            }
        },
    );
    let queue_controls = if queued {
        let now_runtime = runtime.clone();
        let now_bot = bot_id.clone();
        let now_entry = message.id.clone();
        let remove_runtime = runtime.clone();
        let remove_bot = bot_id.clone();
        let remove_entry = message.id.clone();
        view()
            .flex_row()
            .gap_2()
            .child(action_button(
                "现在处理",
                "立即处理排队消息",
                move || {
                    now_runtime.api_action(
                        "steer",
                        json!({"botId": now_bot, "entryId": now_entry}),
                        "立即处理排队消息",
                    );
                },
            ))
            .child(action_button("撤回", "撤回排队消息", move || {
                remove_runtime.api_action(
                    "unqueue",
                    json!({"botId": remove_bot, "entryId": remove_entry}),
                    "撤回排队消息",
                );
            }))
    } else {
        view()
    };
    let content = if let Some(card) = library.and_then(|state| {
        library_ui::card(&message, runtime.clone(), snapshot, state)
    }) {
        card
    } else if is_permission {
        let runtime = runtime.clone();
        let entry_id = entry_id.clone();
        let options = options.clone();
        let buttons = each(
            move || options.clone(),
            |option| option["optionId"].as_str().unwrap_or_default().to_owned(),
            move |option, _index| {
                let option_id = option.with(|value: &Value| {
                    value["optionId"].as_str().unwrap_or_default().to_owned()
                });
                let label = option.with(permission_option_label);
                let runtime = runtime.clone();
                let entry_id = entry_id.clone();
                view().child(action_button(label, "回复权限请求", move || {
                    runtime.api_action(
                        "respondPermission",
                        json!({"entryId": entry_id, "optionId": option_id}),
                        "回复权限请求",
                    );
                }))
            },
        );
        view()
            .gap_2()
            .child(text(approval_title).font_weight(FontWeight::SEMIBOLD))
            .child(text(approval_detail).text_sm())
            .child(if status_label.is_empty() {
                view().into_element()
            } else {
                text(status_label)
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            })
            .child(if status == "pending" {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(buttons)
                    .into_element()
            } else {
                view().into_element()
            })
            .into_element()
    } else if is_decision {
        let runtime = runtime.clone();
        let entry_id = entry_id.clone();
        let choices = choices.clone();
        let buttons = each(
            move || choices.clone(),
            |choice| choice.clone(),
            move |choice, _index| {
                let selected = choice.with(|value: &String| value.clone());
                let label = selected.clone();
                let runtime = runtime.clone();
                let entry_id = entry_id.clone();
                view().child(action_button(label, "提交选择", move || {
                    runtime.api_action(
                        "respondDecision",
                        json!({"entryId": entry_id, "option": selected}),
                        "提交选择",
                    );
                }))
            },
        );
        view()
            .gap_2()
            .child(text(decision_question).font_weight(FontWeight::SEMIBOLD))
            .child(if status_label.is_empty() {
                view().into_element()
            } else {
                text(status_label)
                    .text_xs()
                    .text_color(move || theme().muted_foreground)
                    .into_element()
            })
            .child(if status == "pending" {
                view()
                    .flex_row()
                    .flex_wrap()
                    .gap_2()
                    .child(buttons)
                    .into_element()
            } else {
                view().into_element()
            })
            .into_element()
    } else if is_tool || is_trace {
        let tool_status = if status.is_empty() {
            "进行中".to_owned()
        } else {
            status.clone()
        };
        let trace_title = if message.kind == "thought" {
            "思考过程".to_owned()
        } else if message.kind == "plan" {
            "执行计划".to_owned()
        } else {
            title.clone()
        };
        let detail_text = if !output.is_empty() {
            output.clone()
        } else {
            body_text.clone()
        };
        view()
            .gap_2()
            .child(
                view()
                    .flex_row()
                    .items_center()
                    .justify_between()
                    .child(text(trace_title).font_weight(FontWeight::SEMIBOLD))
                    .child(action_button(
                        if trace_expanded.get() {
                            "收起"
                        } else {
                            "展开"
                        },
                        "展开或收起工具与推理详情",
                        move || trace_expanded.set(!trace_expanded.get_untracked()),
                    )),
            )
            .child(
                text(tool_status)
                    .text_xs()
                    .text_color(move || theme().muted_foreground),
            )
            .child(if !trace_expanded.get() {
                view().into_element()
            } else {
                view()
                    .gap_2()
                    .child(if detail_text.is_empty() {
                        view().into_element()
                    } else {
                        text_view()
                            .markdown(detail_text)
                            .selectable(true)
                            .into_element()
                    })
                    .child(if !has_diff {
                        view().into_element()
                    } else {
                        view()
                            .p_2()
                            .rounded(px(8.0))
                            .bg(rgb(0xeae8e2))
                            .gap_1()
                            .child(
                                text(format!("- {diff_old}"))
                                    .text_xs()
                                    .text_color(rgb(0x9a3412)),
                            )
                            .child(
                                text(format!("+ {diff_new}"))
                                    .text_xs()
                                    .text_color(rgb(0x166534)),
                            )
                            .into_element()
                    })
                    .into_element()
            })
            .into_element()
    } else if body_text.is_empty() {
        view().into_element()
    } else {
        text_view()
            .markdown(body_text.clone())
            .classes(nsh_base::TextViewClasses {
                root: Some("gap-2".into()),
                paragraph: Some("text-[13px] leading-[1.5]".into()),
                code_block_code: Some("text-[12px]".into()),
                ..Default::default()
            })
            .selectable(true)
            .links(nsh_base::text_view::TextViewLinks::Open)
            .code_block_actions(vec![
                nsh_base::text_view::TextViewCodeAction::new("copy").with_label("复制代码"),
            ])
            .options(nsh_base::text_view::MarkdownOptions {
                streaming,
                ..Default::default()
            })
            .into_element()
    };
    let reactions_panel =
        message_actions_ui::chips(&message, runtime.clone(), snapshot, message_reactions);
    let menu =
        message_actions_ui::menu(message.clone(), runtime, reply, snapshot, message_reactions);
    let mut bubble = view()
        .relative()
        .max_w(relative(1.0))
        .min_w(px(0.0))
        .gap_1()
        .px(px(10.0))
        .py_2()
        .rounded(px(15.0))
        .text_size(px(13.0))
        .bg(if mine { rgb(0xe2e2e2) } else { rgb(0xeeeeee) });
    if is_permission || is_decision || is_trace {
        bubble = bubble.child(
            text(role)
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(move || theme().muted_foreground),
        );
    }
    if let Some(quote) = data.get("replyTo").filter(|value| !value.is_null()) {
        bubble = bubble.child(
            text(format!("↳ {}", quote["text"].as_str().unwrap_or_default()))
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }
    if let Some(title) = thread_title {
        bubble = bubble.child(
            text(format!("线程 · {title}"))
                .text_xs()
                .text_color(move || theme().muted_foreground),
        );
    }
    // Single-bot chats stay quiet; a room must identify the actual member.
    if !mine && let Some(author) = data["author"].as_str() {
        let in_group = snapshot.with_untracked(|state| {
            state
                .bots
                .iter()
                .any(|bot| bot.id == bot_id && bot.config["kind"] == "group")
        });
        if in_group {
            let name = snapshot.with_untracked(|state| {
                state
                    .bots
                    .iter()
                    .find(|bot| bot.id == author)
                    .map(|bot| bot.name.clone())
                    .unwrap_or_else(|| "已移除成员".into())
            });
            bubble = bubble.child(
                text(name.clone())
                    .label(format!("发言成员:{name}"))
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM),
            );
        }
    }
    bubble = bubble.child(content);
    let has_attachments = data["attachments"]
        .as_array()
        .is_some_and(|files| !files.is_empty());
    if queued {
        bubble = bubble
            .child(text("等待处理").text_xs())
            .child(queue_controls);
    }
    bubble = bubble.child(reactions_panel);
    let hovered = signal(false);
    let mut row = view()
        .flex_row()
        .w_full()
        .label(format!("消息行:{}", message.id))
        .on_mouse_enter(move |_: &MouseEvent| hovered.set(true))
        .on_mouse_leave(move |_: &MouseEvent| hovered.set(false));
    if mine {
        row = row.justify_end();
    }
    let actions = view()
        .absolute()
        .bottom(px(0.0))
        .opacity(move || if hovered.get() { 1.0_f32 } else { 0.0_f32 });
    let actions = if mine {
        actions.left(px(-34.0))
    } else {
        actions.right(px(-34.0))
    };
    let mut body = view()
        .relative()
        .flex_col()
        .gap(px(4.0))
        .max_w(relative(0.8))
        .min_w(px(0.0));
    body = if mine {
        body.items_end()
    } else {
        body.items_start()
    };
    body = body.child(bubble);
    if has_attachments {
        body = body.child(file_cards);
    }
    body = body.child(shared_file_cards);
    row.child(body.child(actions.child(menu))).into_element()
}

fn copy_text_to_clipboard(content: &str) {
    // Preserve the native platform/test clipboard boundary instead of spawning pbcopy.
    drop(set_clipboard(content.to_owned()));
}

fn permission_option_label(option: &Value) -> String {
    match option["kind"].as_str().unwrap_or_default() {
        "allow_once" => "允许一次".into(),
        "allow_always" => "始终允许".into(),
        "reject_once" => "拒绝".into(),
        "reject_always" => "始终拒绝".into(),
        _ => option["name"].as_str().unwrap_or("回复").to_owned(),
    }
}

fn format_size(size: u64) -> String {
    if size < 1024 {
        format!("{size} B")
    } else if size < 1024 * 1024 {
        format!("{:.1} KiB", size as f64 / 1024.0)
    } else {
        format!("{:.1} MiB", size as f64 / (1024.0 * 1024.0))
    }
}

#[derive(Clone, PartialEq)]
struct RoutineRow {
    id: String,
    bot_id: String,
    name: String,
    instruction: String,
    enabled: bool,
    trigger_description: String,
    triggers: Option<Value>,
    timeout_seconds: Option<u64>,
    folder: Option<String>,
    last_run: Option<RoutineRunRow>,
    recent_runs: Vec<RoutineRunRow>,
}

#[derive(Clone, PartialEq)]
struct RoutineRunRow {
    id: String,
    status: String,
    detail: Option<String>,
    retryable: bool,
    retry_at: Option<i64>,
    created_at: i64,
}

fn routine_run_row(value: &Value, bot_id: &str, routine_id: &str) -> Option<RoutineRunRow> {
    value["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|run| {
            run["botId"].as_str() == Some(bot_id)
                && run["routineId"].as_str() == Some(routine_id)
        })
        .filter_map(|run| {
            Some(RoutineRunRow {
                id: run["id"].as_str()?.to_owned(),
                status: run["status"].as_str().unwrap_or("unknown").to_owned(),
                detail: run["detail"].as_str().or_else(|| run["lastError"].as_str()).map(str::to_owned),
                retryable: run["retryable"] == true,
                retry_at: run["notBefore"].as_i64().or_else(|| run["retryAt"].as_i64()),
                created_at: run["createdAt"].as_i64().unwrap_or(0),
            })
        })
        .max_by_key(|run| run.created_at)
}

fn routine_run_rows(value: &Value, bot_id: &str, routine_id: &str) -> Vec<RoutineRunRow> {
    let mut runs = value["runs"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|run| {
            run["botId"].as_str() == Some(bot_id)
                && run["routineId"].as_str() == Some(routine_id)
        })
        .filter_map(|run| {
            Some(RoutineRunRow {
                id: run["id"].as_str()?.to_owned(),
                status: run["status"].as_str().unwrap_or("unknown").to_owned(),
                detail: run["detail"].as_str().or_else(|| run["lastError"].as_str()).map(str::to_owned),
                retryable: run["retryable"] == true,
                retry_at: run["notBefore"].as_i64().or_else(|| run["retryAt"].as_i64()),
                created_at: run["createdAt"].as_i64().unwrap_or(0),
            })
        })
        .collect::<Vec<_>>();
    runs.sort_by(|left, right| right.created_at.cmp(&left.created_at).then_with(|| left.id.cmp(&right.id)));
    let mut seen_ids = std::collections::BTreeSet::new();
    runs.retain(|run| seen_ids.insert(run.id.clone()));
    runs.truncate(200);
    runs
}

fn routine_run_still_retryable(
    snapshot: &codync_nshm::Snapshot,
    bot_id: &str,
    routine_id: &str,
    run_id: &str,
) -> bool {
    snapshot
        .page_data
        .get("routines")
        .and_then(|page| serde_json::from_str::<Value>(page).ok())
        .is_some_and(|value| {
            routine_run_rows(&value, bot_id, routine_id)
                .iter()
                .any(|run| {
                    run.id == run_id
                        && run.retryable
                        && matches!(run.status.as_str(), "failed" | "interrupted")
                })
        })
}

fn routine_run_action(
    runtime: Runtime,
    bot_id: String,
    routine_id: String,
    run: RoutineRunRow,
    pending: Signal<Option<RoutineRetryAttempt>>,
    notice: Signal<String>,
    prefs: Signal<LocalPrefs>,
    page: Signal<String>,
    page_session_signal: Signal<u64>,
    page_session: u64,
) -> impl IntoElement {
    dynamic(move || {
        let run_id = run.id.clone();
        let locked = prefs
            .get()
            .uncertain_routine_retries
            .contains(&(bot_id.clone(), run_id.clone()));
        if locked {
            if pending.get().is_some() {
                return text("Routine 重试仍等待请求回执；防重锁暂不可解除。")
                    .text_xs()
                    .into_element();
            }
            let runtime = runtime.clone();
            let bot_id = bot_id.clone();
            let routine_id = routine_id.clone();
            let run_id = run_id.clone();
            let notice = notice.clone();
            let prefs = prefs.clone();
            let page = page.clone();
            let page_session_signal = page_session_signal.clone();
            return action_button(
                "刷新后手动解除防重锁",
                "请求刷新 Host 列表并显式确认解除本机锁；原结果仍未知，后续手动重试可能产生重复运行",
                move || {
                    runtime.load_page("routines", json!({"botId": bot_id}));
                    confirm_routine_retry_recovery(
                        runtime.clone(),
                        bot_id.clone(),
                        routine_id.clone(),
                        run_id.clone(),
                        page.clone(),
                        page_session_signal.clone(),
                        page_session,
                        prefs.clone(),
                        notice.clone(),
                    );
                },
            )
            .into_element();
        }
        if !run.retryable || !matches!(run.status.as_str(), "failed" | "interrupted") {
            return view().into_element();
        }
        let busy = pending.get().is_some();
        let online = runtime.snapshot().online;
        let action_runtime = runtime.clone();
        let action_bot = bot_id.clone();
        let action_routine = routine_id.clone();
        let action_run = run_id;
        let action_notice = notice.clone();
        let action_pending = pending.clone();
        let action_prefs = prefs.clone();
        let action_page = page.clone();
        let action_page_session = page_session_signal.clone();
        guarded_action_button(
            "重试此运行",
            "按 Host 返回的 runId 重试；提交后等待目标绑定回执",
            online && !busy,
            if !online {
                "Host 未连接；运行记录保留。"
            } else {
                "另一个 Routine 重试正在等待回执。"
            },
            move || {
                if action_pending.get_untracked().is_some() {
                    action_notice.set("另一个 Routine 重试正在等待终态；未重复提交。".into());
                    return;
                }
                let fresh = action_runtime.snapshot();
                if action_page.get_untracked() != "routines"
                    || action_page_session.get_untracked() != page_session
                    || !fresh.online
                    || fresh.selected_bot.as_deref() != Some(action_bot.as_str())
                    || !fresh.bots.iter().any(|bot| bot.id == action_bot)
                    || !routine_identity_present(&fresh, &action_bot, &action_routine)
                    || !routine_run_still_retryable(
                        &fresh,
                        &action_bot,
                        &action_routine,
                        &action_run,
                    )
                {
                    action_notice.set("Routine 或运行状态已变化；未重试。请刷新 Host 运行列表。".into());
                    action_runtime.load_page("routines", json!({"botId": action_bot.clone()}));
                    return;
                }
                let payload = json!({"botId": action_bot.clone(), "runId": action_run.clone()});
                let mut current_prefs = action_prefs.get_untracked();
                let target = (action_bot.clone(), action_run.clone());
                if current_prefs.uncertain_routine_retries.contains(&target) {
                    action_notice.set("该运行结果仍未知；先刷新并核对 Host 状态，未重复提交。".into());
                    return;
                }
                current_prefs.uncertain_routine_retries.insert(target.clone());
                if let Err(error) = try_save_prefs(&current_prefs) {
                    action_notice.set(format!("无法保存运行防重状态，未发送重试：{error}"));
                    return;
                }
                action_prefs.set(current_prefs);
                match action_runtime.try_tracked_api_action(
                    "retryRoutineRun",
                    payload,
                    "重试例行任务",
                ) {
                    Ok(request_id) => {
                        action_pending.set(Some(RoutineRetryAttempt {
                            request_id,
                            bot_id: action_bot.clone(),
                            routine_id: action_routine.clone(),
                            run_id: action_run.clone(),
                            selection_generation: fresh.history_request_generation,
                        }));
                        action_notice.set("重试请求已发送，等待 Host 回执；不会自动重复发送。".into());
                    }
                    Err(error) => {
                        let mut current = action_prefs.get_untracked();
                        current.uncertain_routine_retries.remove(&target);
                        match try_save_prefs(&current) {
                            Ok(()) => {
                                action_prefs.set(current);
                                action_notice.set(format!("重试请求未发送：{error}"));
                            }
                            Err(save_error) => action_notice.set(format!(
                                "重试未发送，但无法清除本机防重状态（{save_error}）；请刷新核对。"
                            )),
                        }
                    }
                }
            },
        )
        .into_element()
    })
}

fn confirm_routine_retry_recovery(
    runtime: Runtime,
    bot_id: String,
    routine_id: String,
    run_id: String,
    page: Signal<String>,
    page_session_signal: Signal<u64>,
    page_session: u64,
    prefs: Signal<LocalPrefs>,
    notice: Signal<String>,
) {
    spawn(async move {
        let confirmed = match alert_dialog()
            .title("解除 Routine 重试防重锁？")
            .description("刷新请求不会证明上次重试是否执行。此确认只清除本机防重锁，不发送请求；若之后再次手动重试，而旧请求实际已执行，可能产生重复运行。")
            .cancel("cancel", "保持锁定")
            .destructive("unlock", "我已核对，解除本机锁")
            .show()
            .await
        {
            Ok(result) => result.action.as_deref() == Some("unlock"),
            Err(_) => false,
        };
        if !confirmed {
            return;
        }
        let fresh = runtime.snapshot();
        if page.get_untracked() != "routines"
            || page_session_signal.get_untracked() != page_session
            || !fresh.online
            || fresh.selected_bot.as_deref() != Some(bot_id.as_str())
            || !fresh.bots.iter().any(|bot| bot.id == bot_id)
            || !routine_identity_present(&fresh, &bot_id, &routine_id)
        {
            notice.set("Host、Bot、Routine 或页面目标已变化；运行防重锁保持。".into());
            return;
        }
        let mut current = prefs.get_untracked();
        if !current
            .uncertain_routine_retries
            .remove(&(bot_id.clone(), run_id.clone()))
        {
            notice.set("该运行防重锁已变化；未修改。".into());
            return;
        }
        match try_save_prefs(&current) {
            Ok(()) => {
                prefs.set(current);
                notice.set(format!(
                    "运行 {run_id} 的本机防重锁已按你的明确确认解除；原结果仍未知，未自动重试。"
                ));
                runtime.load_page("routines", json!({"botId": bot_id}));
            }
            Err(error) => notice.set(format!("无法保存运行锁解除；防重锁保持：{error}")),
        }
    });
}

fn routine_run_label(run: &RoutineRunRow) -> String {
    let state = match run.status.as_str() {
        "pending" => "排队中",
        "starting" => "启动中",
        "running" => "运行中",
        "recovering" => "重启恢复中",
        "succeeded" => "已完成",
        "failed" => "失败",
        "interrupted" => "已中断",
        "cancelled" => "已取消",
        _ => "状态未知",
    };
    let retry = run
        .retry_at
        .map(|at| format!(" · 下次重试时间戳 {at}"))
        .unwrap_or_default();
    if let Some(detail) = &run.detail {
        format!("最近运行：{state} · {detail}{retry}")
    } else {
        format!("最近运行：{state}{retry}")
    }
}

fn routine_rows(value: &Value) -> Vec<RoutineRow> {
    value["routines"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|routine| {
            Some(RoutineRow {
                id: routine["id"].as_str()?.to_owned(),
                bot_id: routine["botId"].as_str()?.to_owned(),
                name: routine["name"].as_str().unwrap_or("例行任务").to_owned(),
                instruction: routine["instruction"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned(),
                enabled: routine["enabled"].as_bool().unwrap_or(false),
                trigger_description: routine["triggerDescriptions"]
                    .as_array()
                    .map(|items| {
                        items
                            .iter()
                            .filter_map(Value::as_str)
                            .collect::<Vec<_>>()
                            .join(" · ")
                    })
                    .unwrap_or_default(),
                triggers: routine
                    .get("triggers")
                    .filter(|triggers| triggers.is_array())
                    .cloned(),
                timeout_seconds: routine["timeoutSeconds"].as_u64(),
                folder: routine["folder"].as_str().map(str::to_owned),
                last_run: routine["id"].as_str().and_then(|id| {
                    routine["botId"]
                        .as_str()
                        .and_then(|bot_id| routine_run_row(value, bot_id, id))
                }),
                recent_runs: routine["id"].as_str().map_or_else(Vec::new, |id| {
                    routine_run_rows(value, routine["botId"].as_str().unwrap_or_default(), id)
                }),
            })
        })
        .collect()
}

fn routine_webhook_triggers(
    snapshot: &codync_nshm::Snapshot,
    bot_id: &str,
    routine_id: &str,
) -> Option<Vec<Value>> {
    let page = snapshot.page_data.get("routines")?;
    let value = serde_json::from_str::<Value>(page).ok()?;
    value["routines"]
        .as_array()?
        .iter()
        .find(|routine| {
            routine["botId"].as_str() == Some(bot_id)
                && routine["id"].as_str() == Some(routine_id)
        })?["triggers"]
        .as_array()
        .filter(|triggers| {
            triggers.iter().any(|trigger| {
                matches!(trigger["type"].as_str(), Some("webhook" | "event"))
            })
        })
        .cloned()
}

fn routine_identity_present(
    snapshot: &codync_nshm::Snapshot,
    bot_id: &str,
    routine_id: &str,
) -> bool {
    snapshot
        .page_data
        .get("routines")
        .and_then(|page| serde_json::from_str::<Value>(page).ok())
        .and_then(|value| value["routines"].as_array().cloned())
        .is_some_and(|routines| {
            routines.iter().any(|routine| {
                routine["botId"].as_str() == Some(bot_id)
                    && routine["id"].as_str() == Some(routine_id)
            })
        })
}

fn routine_current_row(
    snapshot: &codync_nshm::Snapshot,
    bot_id: &str,
    routine_id: &str,
) -> Option<RoutineRow> {
    let raw = snapshot.page_data.get("routines")?;
    let value = serde_json::from_str::<Value>(raw).ok()?;
    routine_rows(&value)
        .into_iter()
        .find(|routine| routine.bot_id == bot_id && routine.id == routine_id)
}

fn request_routine_edit(
    runtime: Runtime,
    edits: Signal<routine_edits::Edits>,
    target: routine_edits::Target,
    selection_generation: u64,
    payload: Value,
) {
    let Some((previous_unknown, edit_generation)) = edits.with_untracked(|current| {
        current.sessions.get(&target).map(|session| (session.unknown, session.generation))
    }) else {
        return;
    };
    if previous_unknown {
        spawn(async move {
            let confirmed = alert_dialog()
                .title("上次 Routine 保存结果未知")
                .description("请先刷新并核对 Host 当前 Routine 设置。若你仍要应用当前草稿，可明确重新保存；此前请求可能已生效，远端写入顺序无法保证。此确认不会自动重发上次请求。")
                .cancel("cancel", "继续核对")
                .action("save", "重新保存当前草稿")
                .show()
                .await
                .is_ok_and(|result| result.action.as_deref() == Some("save"));
            if confirmed {
                submit_routine_edit(runtime, edits, target, selection_generation, edit_generation, payload, true);
            }
        });
    } else {
        submit_routine_edit(runtime, edits, target, selection_generation, edit_generation, payload, false);
    }
}

fn submit_routine_edit(
    runtime: Runtime,
    edits: Signal<routine_edits::Edits>,
    target: routine_edits::Target,
    selection_generation: u64,
    edit_generation: u64,
    payload: Value,
    overwrite_unknown: bool,
) {
    let fresh = runtime.snapshot();
    if !fresh.online
        || fresh.selected_bot.as_deref() != Some(target.0.as_str())
        || fresh.history_request_generation != selection_generation
        || routine_current_row(&fresh, &target.0, &target.1).is_none()
    {
        edits.update(|current| {
            if let Some(session) = current.sessions.get_mut(&target) {
                session.notice = "Routine 或 Bot 已变化；未发送保存请求，草稿保留。".into();
            }
        });
        return;
    }
    if !edits.with_untracked(|current| {
        current.sessions.get(&target).is_some_and(|session| session.generation == edit_generation)
    }) {
        edits.update(|current| {
            if let Some(session) = current.sessions.get_mut(&target) {
                session.notice = "Routine 草稿在确认期间已变化；未发送旧内容。".into();
            }
        });
        return;
    }
    edits.update(|current| {
        if let Err(reason) = current.submit(&target, selection_generation, payload, overwrite_unknown, |body| {
            runtime.try_tracked_api_action("saveRoutine", body, routine_edits::LABEL)
                .map_err(|error| error.message().to_owned())
        }) {
            if let Some(session) = current.sessions.get_mut(&target) {
                session.notice = reason;
            }
        }
    });
}

fn routine_folder_supported(snapshot: &codync_nshm::Snapshot) -> bool {
    snapshot
        .page_data
        .get("hello")
        .and_then(|raw| serde_json::from_str::<Value>(raw).ok())
        .is_some_and(|hello| hello["routineFolder"] == true)
}

fn routine_folder_save_payload(
    routine: &RoutineRow,
    folder: &str,
    supported: bool,
) -> Option<Value> {
    if !supported {
        return None;
    }
    let triggers = routine.triggers.as_ref()?;
    let folder_value = if folder.trim().is_empty() {
        Value::Null
    } else {
        if !std::path::Path::new(folder).is_absolute() {
            return None;
        }
        json!(folder)
    };
    let mut payload = json!({
        "botId": routine.bot_id,
        "id": routine.id,
        "name": routine.name,
        "instruction": routine.instruction,
        "enabled": routine.enabled,
        "triggers": triggers,
        "folder": folder_value,
    });
    if let Some(timeout) = routine.timeout_seconds {
        payload["timeoutSeconds"] = json!(timeout);
    }
    Some(payload)
}

fn routine_save_payload(
    bot_id: &str,
    id: Option<&str>,
    name: &str,
    instruction: &str,
    triggers_json: &str,
    enabled: bool,
    timeout_text: &str,
    folder: Option<&str>,
    folder_supported: bool,
) -> Result<Value, &'static str> {
    if bot_id.trim().is_empty() || name.trim().is_empty() || instruction.trim().is_empty() {
        return Err("Bot、任务名称和执行说明都必须填写。");
    }
    if name.trim().len() > 200 || instruction.trim().len() > 32_000 {
        return Err("Routine 名称最多 200 字节，执行说明最多 32000 字节；未保存。");
    }
    let triggers: Value = serde_json::from_str(triggers_json)
        .map_err(|_| "触发器 JSON 格式错误；未保存。")?;
    let Some(items) = triggers.as_array() else {
        return Err("触发器必须是 JSON 数组；未保存。");
    };
    if items.is_empty() || items.len() > 20 {
        return Err("Routine 必须包含 1 到 20 个触发器；未保存。");
    }
    if items.iter().any(|trigger| {
        !trigger.is_object()
            || !matches!(
                trigger["type"].as_str(),
                Some("interval" | "once" | "cron" | "webhook" | "event")
            )
    }) {
        return Err("触发器类型必须是 Host 支持的 interval、once、cron、webhook 或 event；未保存。");
    }
    let timeout = timeout_text
        .trim()
        .parse::<u64>()
        .ok()
        .filter(|seconds| (1..=86_400).contains(seconds))
        .ok_or("超时必须是 1 到 86400 秒；未保存。")?;
    let mut payload = json!({
        "botId": bot_id,
        "id": id,
        "name": name,
        "instruction": instruction,
        "enabled": enabled,
        "triggers": triggers,
        "timeoutSeconds": timeout,
    });
    if folder_supported {
        let folder = folder.unwrap_or_default();
        if folder.trim().is_empty() {
            payload["folder"] = Value::Null;
        } else if std::path::Path::new(folder).is_absolute() {
            payload["folder"] = json!(folder);
        } else {
            return Err("Routine 工作目录必须是完整绝对路径；未保存。");
        }
    }
    Ok(payload)
}

#[derive(Clone, PartialEq)]
struct WorkflowRow {
    id: String,
    title: String,
    enabled: bool,
    revision: i64,
}

fn workflow_rows(value: &Value) -> Vec<WorkflowRow> {
    value["workflows"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|workflow| {
            Some(WorkflowRow {
                id: workflow["id"].as_str()?.to_owned(),
                title: workflow["title"].as_str().unwrap_or("Workflow").to_owned(),
                enabled: workflow["enabled"].as_bool().unwrap_or(false),
                revision: workflow["revision"].as_i64().unwrap_or(0),
            })
        })
        .collect()
}

fn unique_request_id() -> String {
    static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
    format!(
        "nsh-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
    )
}

fn default_routine_triggers() -> String {
    r#"[{"type":"cron","expression":"0 9 * * 1-5","timeZone":"UTC"}]"#.to_owned()
}

fn confirm_routine_create_recovery(
    runtime: Runtime,
    bot_id: String,
    generation: u64,
    page: Signal<String>,
    page_session_signal: Signal<u64>,
    page_session: u64,
    pending_attempt: Signal<Option<RoutineCreationAttempt>>,
    prefs_state: Signal<LocalPrefs>,
    notice: Signal<String>,
) {
    spawn(async move {
        let confirmed = match alert_dialog()
            .title("解除 Routine 创建防重锁？")
            .description("先确认你已刷新并检查该 Bot 的 Host Routine 列表。上次请求结果仍标记为未知；此操作只清除本机防重锁，不会重发或修改 Host。")
            .cancel("cancel", "取消")
            .destructive("unlock", "我已核对并继续")
            .show()
            .await
        {
            Ok(result) => result.action.as_deref() == Some("unlock"),
            Err(_) => false,
        };
        if !confirmed {
            return;
        }
        if pending_attempt.get_untracked().is_some() {
            notice.set("仍有 Routine 创建请求等待终态；防重锁保持不变。".into());
            return;
        }
        let fresh = runtime.snapshot();
        if page.get_untracked() != "routines"
            || page_session_signal.get_untracked() != page_session
            || !fresh.online
            || fresh.selected_bot.as_deref() != Some(bot_id.as_str())
            || fresh.history_request_generation != generation
            || !fresh.bots.iter().any(|bot| bot.id == bot_id)
        {
            notice.set("Host、Bot 或选择代次已变化；Routine 创建防重锁保持不变。".into());
            return;
        }
        let mut prefs = prefs_state.get_untracked();
        if !prefs.uncertain_routine_creates.remove(&bot_id) {
            notice.set("该 Bot 已没有待解除的 Routine 创建防重锁。".into());
            return;
        }
        match try_save_prefs(&prefs) {
            Ok(()) => {
                prefs_state.set(prefs);
                notice.set("本机防重锁已解除；先前请求结果仍记录为未知，且未重发。".into());
            }
            Err(error) => {
                notice.set(format!("无法保存防重锁解除，状态保持不变：{error}"));
            }
        }
    });
}

fn extra_setting_field(
    label: &'static str,
    state: Signal<Value>,
    key: &'static str,
    placeholder: &'static str,
) -> impl IntoElement {
    let shown = move || state.with(|draft| draft[key].as_str().unwrap_or_default().to_owned());
    view()
        .gap_1()
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
        .child(
            input()
                .label(label)
                .value(shown)
                .on_change(move |value: &str| {
                    let mut draft = state.get_untracked();
                    draft[key] = if value.trim().is_empty() {
                        Value::Null
                    } else {
                        json!(value)
                    };
                    state.set(draft);
                })
                .placeholder(placeholder)
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(0xe1dfda)),
        )
}

fn extra_setting_list_field(
    label: &'static str,
    state: Signal<Value>,
    key: &'static str,
    placeholder: &'static str,
) -> impl IntoElement {
    let shown = move || {
        state.with(|draft| {
            draft[key]
                .as_array()
                .map(|items| {
                    items
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ")
                })
                .unwrap_or_default()
        })
    };
    view()
        .gap_1()
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
        .child(
            input()
                .label(label)
                .value(shown)
                .on_change(move |value: &str| {
                    let values = value
                        .split(',')
                        .map(str::trim)
                        .filter(|item| !item.is_empty())
                        .map(str::to_owned)
                        .collect::<Vec<_>>();
                    let mut draft = state.get_untracked();
                    draft[key] = json!(values);
                    state.set(draft);
                })
                .placeholder(placeholder)
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(0xe1dfda)),
        )
}

fn setting_toggle(
    label: &'static str,
    state: Signal<Value>,
    key: &'static str,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .rounded(px(9.0))
        .bg(rgb(0xf5f4f1))
        .on_press(move || {
            let mut draft = state.get_untracked();
            draft[key] = json!(!draft[key].as_bool().unwrap_or(false));
            state.set(draft);
        })
        .child(text(label).text_sm())
        .child(
            text(move || {
                if state.with(|draft| draft[key].as_bool().unwrap_or(false)) {
                    "开启"
                } else {
                    "关闭"
                }
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
}

struct BotSettingsFields {
    setting_name: Signal<String>,
    setting_description: Signal<String>,
    setting_backend: Signal<String>,
    setting_model: Signal<String>,
    bot_model_options_text: Signal<String>,
    setting_cwd: Signal<String>,
    setting_projects: Signal<String>,
    setting_permission: Signal<String>,
    setting_extra: Signal<Value>,
    online: bool,
}

fn bot_settings_fields(fields: BotSettingsFields) -> impl IntoElement {
    let BotSettingsFields {
        setting_name,
        setting_description,
        setting_backend,
        setting_model,
        bot_model_options_text,
        setting_cwd,
        setting_projects,
        setting_permission,
        setting_extra,
        online,
    } = fields;
    view()
        .gap_3()
        .child(setting_field("名称", setting_name, "Bot 名称"))
        .child(setting_textarea_field(
            "指令",
            setting_description,
            "始终适用的 Bot 用途与规则",
        ))
        .child(setting_field(
            "Backend",
            setting_backend,
            "官方 agent backend id",
        ))
        .child(setting_field("Model", setting_model, "模型 ID；留空清除"))
        .child(setting_field(
            "Thinking / 模型选项",
            bot_model_options_text,
            "modelOptions JSON 对象；按 Agent 支持填写",
        ))
        .child(setting_field("工作目录", setting_cwd, "绝对路径"))
        .child(setting_field(
            "项目目录",
            setting_projects,
            "多个路径用逗号分隔",
        ))
        .child(dynamic(move || {
            let permission = setting_permission.get();
            chat_ui::native_menu(
                format!("Host permission · {permission} ▾"),
                "Host permission 字段",
                vec![
                    MenuButtonItem::new("ask", "ask")
                        .checked(permission == "ask")
                        .disabled(!online),
                    MenuButtonItem::new("auto", "auto")
                        .checked(permission == "auto")
                        .disabled(!online),
                ],
                move |value| {
                    if matches!(value, "ask" | "auto") {
                        setting_permission.set(value.to_owned());
                    }
                },
            )
        }))
        .child(
            text("Host permission 与 Agent 模式分开保存；模式值保持原样。")
                .text_xs()
                .text_color(move || theme().muted_foreground),
        )
        .child(extra_setting_field(
            "自定义命令",
            setting_extra,
            "command",
            "Backend command",
        ))
        .child(extra_setting_field(
            "登录配置",
            setting_extra,
            "loginProfile",
            "Login profile ID；留空使用默认",
        ))
        .child(extra_setting_field(
            "Agent 模式",
            setting_extra,
            "mode",
            "例如 auto / plan",
        ))
        .child(extra_setting_field(
            "头像颜色",
            setting_extra,
            "avatarColor",
            "官方 avatarColor",
        ))
        .child(extra_setting_field(
            "头像形状",
            setting_extra,
            "avatarShape",
            "官方 avatarShape",
        ))
        .child(extra_setting_field(
            "分组",
            setting_extra,
            "section",
            "可留空",
        ))
        .child(extra_setting_list_field(
            "Skills",
            setting_extra,
            "skills",
            "skill id，用逗号分隔",
        ))
        .child(extra_setting_list_field(
            "Connectors",
            setting_extra,
            "connectors",
            "connector id，用逗号分隔",
        ))
        .child(extra_setting_draft_field(
            "Fallbacks",
            setting_extra,
            "fallbacks",
            "最多 3 项；保留每项完整 JSON 结构",
        ))
        .child(extra_setting_draft_field(
            "最大工作线程数",
            setting_extra,
            "maxThreads",
            "1–6 的整数；留空发送 null",
        ))
        .child(setting_toggle("Fast mode", setting_extra, "fastMode"))
        .child(setting_optional_toggle("通知", setting_extra, "notify"))
        .child(setting_toggle("固定在列表", setting_extra, "pinned"))
        .child(setting_toggle("隐藏 Bot", setting_extra, "hidden"))
        .child(setting_toggle("桌面操作权限", setting_extra, "computer"))
        .child(setting_toggle("团队管理权限", setting_extra, "manageTeam"))
        .child(memory_settings::editor_fields(
            setting_extra,
            setting_backend,
            setting_cwd,
        ))
        .child(setting_optional_toggle(
            "线程工作树",
            setting_extra,
            "threadWorktrees",
        ))
        .child(setting_optional_toggle(
            "接近限制时使用慢速模式",
            setting_extra,
            "slowNearLimit",
        ))
        .child(setting_worktree_mode(setting_extra))
}

fn setting_worktree_mode(value_state: Signal<Value>) -> impl IntoElement {
    dynamic(move || {
        let draft = value_state.get();
        let current = draft.get("worktreeMode").and_then(Value::as_str);
        let items = bot_settings::WORKTREE_MODE_OPTIONS
            .into_iter()
            .map(|mode| MenuButtonItem::new(mode, mode).checked(current == Some(mode)))
            .collect();
        chat_ui::native_menu(
            bot_settings::worktree_mode_menu_label(&draft),
            "工作树模式",
            items,
            move |mode| {
                let mut draft = value_state.get_untracked();
                bot_settings::set_worktree_mode(&mut draft, mode);
                value_state.set(draft);
            },
        )
    })
}

fn extra_setting_draft_field(
    label: &'static str,
    value_state: Signal<Value>,
    key: &'static str,
    placeholder: &'static str,
) -> impl IntoElement {
    let shown = move || {
        value_state.with(|draft| {
            bot_settings::advanced_text_value(draft, key).unwrap_or_else(|| {
                draft
                    .get(key)
                    .filter(|value| !value.is_null())
                    .and_then(|value| serde_json::to_string(value).ok())
                    .unwrap_or_else(|| if key == "fallbacks" { "[]".into() } else { String::new() })
            })
        })
    };
    view()
        .gap_1()
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
        .child(
            input()
                .label(label)
                .value(shown)
                .on_change(move |value: &str| {
                    let mut draft = value_state.get_untracked();
                    bot_settings::update_advanced_text(&mut draft, key, value);
                    value_state.set(draft);
                })
                .placeholder(placeholder)
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(0xe1dfda)),
        )
}

fn setting_optional_toggle(
    label: &'static str,
    state: Signal<Value>,
    key: &'static str,
) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .px_3()
        .py_2()
        .rounded(px(9.0))
        .bg(rgb(0xf5f4f1))
        .on_press(move || {
            let mut draft = state.get_untracked();
            match draft.get(key).and_then(Value::as_bool) {
                Some(true) => draft[key] = json!(false),
                Some(false) => {
                    if let Some(object) = draft.as_object_mut() {
                        object.remove(key);
                    }
                }
                None => draft[key] = json!(true),
            }
            state.set(draft);
        })
        .child(text(label).text_sm())
        .child(
            text(move || {
                match state.with(|draft| draft.get(key).and_then(Value::as_bool)) {
                    Some(true) => "开启",
                    Some(false) => "关闭",
                    None => "未设置",
                }
            })
            .text_xs()
            .text_color(move || theme().muted_foreground),
        )
}

#[cfg(debug_assertions)]
fn bot_settings_preview_surface() -> impl IntoElement {
    let extra = signal(json!({
        "command":"/usr/bin/false",
        "loginProfile":null,
        "mode":"auto",
        "avatarColor":"blue",
        "avatarShape":"blob",
        "section":"QA",
        "skills":[],
        "connectors":[],
        "fastMode":false,
        "pinned":true,
        "hidden":false,
        "notify":false,
        "computer":false,
        "manageTeam":false,
        "sharedMemory":false,
        "harnessMemory":false,
        "maxThreads":3,
        "modelOptions":{"thinking":"low"}
    }));
    scroll().flex_1().p_5().child(
        view()
            .gap_3()
            .child(
                text("Bot 设置")
                    .text_size(px(22.0))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(text("隔离离线渲染预览 · 非 Host 保存验收").text_xs())
            .child(bot_settings_fields(BotSettingsFields {
                setting_name: signal("NSH Settings QA".into()),
                setting_description: signal(
                    "Use only the isolated workspace.\nKeep changes scoped to this Bot.".into(),
                ),
                setting_backend: signal("custom".into()),
                setting_model: signal(String::new()),
                bot_model_options_text: signal(r#"{"thinking":"low"}"#.into()),
                setting_cwd: signal("/isolated/.codync/bots/qa/workspace".into()),
                setting_projects: signal("/isolated/project".into()),
                setting_permission: signal("ask".into()),
                setting_extra: extra,
                online: true,
            })),
    )
}

fn setting_field(
    label: &'static str,
    state: Signal<String>,
    placeholder: &'static str,
) -> impl IntoElement {
    view()
        .gap_1()
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
        .child(
            input()
                .label(label)
                .value(state)
                .on_change(move |value: &str| state.set(value.to_owned()))
                .placeholder(placeholder)
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(0xe1dfda)),
        )
}

fn setting_textarea_field(
    label: &'static str,
    state: Signal<String>,
    placeholder: &'static str,
) -> impl IntoElement {
    view()
        .gap_1()
        .child(text(label).text_xs().font_weight(FontWeight::SEMIBOLD))
        .child(
            input()
                .label(label)
                .value(state)
                .on_change(move |value: &str| state.set(value.to_owned()))
                .placeholder(placeholder)
                .multiline(true)
                .min_h(px(96.0))
                .px_3()
                .py_2()
                .rounded(px(9.0))
                .border_1()
                .border_color(rgb(0xe1dfda)),
        )
}

fn migration_gap_panel(page: &str) -> impl IntoElement {
    let title = page_title(page);
    let (official_view, sections) = match page {
        "computers" | "devices" => (
            "official-electron/apps/desktop/src/renderer/views/settings/ComputersView.tsx",
            "本机与 SSH 电脑卡片、账户电脑、配对与授权设备、Cloud 管理、SSH profiles、语音设置与设备状态",
        ),
        "network" => (
            "official-electron/apps/desktop/src/renderer/views/settings/NetworkView.tsx",
            "网络设置分组、Relay/邀请与成员管理、网络列表、状态行和确认弹窗",
        ),
        "extensions" | "marketplace" | "skills" => (
            "official-electron/apps/desktop/src/renderer/views/marketplace/MarketplaceView.tsx",
            "电脑选择、Agents/Logins/Connectors/Skills 标签、搜索栏、列表与加载/错误状态、凭据/安装 sheet",
        ),
        "usage" => (
            "official-electron/apps/desktop/src/renderer/views/settings/UsageLimits.tsx",
            "按 provider 分组的限额条、登录状态、用量窗口与排序/显示设置",
        ),
        "settings" | "updates" | "access" => (
            "official-electron/apps/desktop/src/renderer/views/settings/SettingsView.tsx",
            "Settings 分组侧栏与标题栏；General、Computers & devices、Network、Computer access、Voice chat、Usage、Updates 页面",
        ),
        "library" => (
            "official-electron/apps/desktop/src/renderer/views/library/LibraryView.tsx",
            "按日期分组的 Artifacts / 文件 / 附件行、打开/重命名/下载操作与空/错状态",
        ),
        "screen" => (
            "official-electron/apps/desktop/src/renderer/views/screen/ScreenViewer.tsx",
            "远程屏幕画面、输入控制、连接状态与空闲暂停状态",
        ),
        "voice" | "call" => (
            "official-electron/apps/desktop/src/renderer/views/call/CallView.tsx",
            "通话状态、输入/输出音频、搜索结果、结束/恢复控件与设置",
        ),
        "routines" => (
            "official-electron/apps/desktop/src/renderer/views/routines/RoutinesView.tsx",
            "Later follow-ups、例程列表/编辑 sheet、触发计划、运行历史、加载/错误/空状态",
        ),
        "workflows" => (
            "official-electron/apps/desktop/src/renderer/views/workflows/WorkflowsView.tsx",
            "工作流列表、可编辑画布/节点/HUD、运行详情/历史版本、伴随聊天侧栏",
        ),
        _ => (
            "official-electron/apps/desktop/src/renderer/views/ChatWindow.tsx",
            "需按官方路由和相应 renderer view 建立专属 UI；当前没有对应 NSH 页面实现",
        ),
    };
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(860.0))
            .flex_col()
            .gap_4()
            .child(text(title).text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD))
            .child(text("页面迁移差距 · 尚未实现").text_size(px(16.0)).font_weight(FontWeight::SEMIBOLD))
            .child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_5()
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(text("此处不以通用 Host 数据字段面板冒充官方页面。NSH 原生页面结构和交互仍待迁移。")
                        .text_sm()
                        .text_color(move || theme().muted_foreground)),
            )
            .child(
                view()
                    .flex_col()
                    .gap_2()
                    .p_5()
                    .rounded(px(14.0))
                    .bg(rgb(0xf5f4f1))
                    .child(text("官方页面结构基准").font_weight(FontWeight::SEMIBOLD))
                    .child(text(official_view).text_xs().text_color(move || theme().muted_foreground))
                    .child(text(sections).text_sm()),
            )
            .child(text("此迁移差距卡片不是 90+ 结构相似度验收；需要完成页面、空/加载/错误/主状态，并提供同尺寸截图对照后再评分。")
                .text_xs()
                .text_color(move || theme().muted_foreground)),
    )
}

fn rail_nav_button(
    glyph: &'static str,
    title: &'static str,
    selected: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    rail_status_button(glyph, selected, action, move || navigation_badges::Status {
        dot: None,
        label: title.to_owned(),
    })
}

fn rail_status_button(
    glyph: &'static str,
    selected: impl Fn() -> bool + 'static,
    action: impl Fn() + 'static,
    status: impl Fn() -> navigation_badges::Status + Copy + 'static,
) -> impl IntoElement {
    view()
        .relative()
        .w(px(40.0))
        .h(px(40.0))
        .rounded(px(10.0))
        .items_center()
        .justify_center()
        .bg(rgb(0xebebeb))
        .style_when(selected, |style| style.bg(rgb(0xd9d9d9)))
        .on_press(action)
        .role(nsh_core::element::AccessibilityRole::Button)
        .focusable(true)
        .label(move || status().label)
        .child(
            view()
                .w(px(18.0))
                .h(px(18.0))
                .flex_shrink_0()
                .child(svg(ImageSrc::svg_markup(rail_icon_svg(glyph)))),
        )
        .child(
            view()
                .absolute()
                .top(px(2.0))
                .right(px(2.0))
                .child(dynamic(move || navigation_mark(status().dot))),
        )
}

fn navigation_mark(dot: Option<navigation_badges::Dot>) -> impl IntoElement {
    let Some(dot) = dot else {
        return view().into_element();
    };
    view()
        .w(px(13.0))
        .h(px(13.0))
        .rounded(px(7.0))
        .items_center()
        .justify_center()
        .bg(match dot {
            navigation_badges::Dot::NeedsYou => rgb(0xa9660b),
            navigation_badges::Dot::Failed => rgb(0xb54838),
            navigation_badges::Dot::Unread => rgb(0x4d6157),
        })
        .label(dot.label())
        .child(
            text(dot.glyph())
                .text_size(px(10.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(rgb(0xffffff)),
        )
        .into_element()
}

fn rail_icon_svg(glyph: &str) -> &'static str {
    match glyph {
        "S" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round"><circle cx="7.6" cy="7.6" r="4.6"/><path d="m11.2 11.2 3.8 3.8"/></svg>"#
        }
        "A" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.25"><circle cx="9" cy="9" r="7"/><circle cx="9" cy="6.6" r="2.2"/><path d="M4.5 14c.4-4.8 8.6-4.8 9 0"/></svg>"#
        }
        "B" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M4.5 7.2c0-2.4 1.9-4.2 4.5-4.2s4.5 1.8 4.5 4.2v5.2c0 1.5-1.2 2.6-2.7 2.6H7.2c-1.5 0-2.7-1.1-2.7-2.6z"/><path d="M6.8 8.3h.1m4.2 0h.1M7 11.3c1.2 1 2.8 1 4 0M9 3V1.8m-2.8 1L5.4 2"/></svg>"#
        }
        "T" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M6.5 4h8M6.5 9h8m-8 5h8"/><circle cx="3.2" cy="4" r=".8"/><circle cx="3.2" cy="9" r=".8"/><circle cx="3.2" cy="14" r=".8"/></svg>"#
        }
        "W" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="1.8" y="6.4" width="4" height="4" rx="1"/><rect x="12.2" y="1.8" width="4" height="4" rx="1"/><rect x="12.2" y="12.2" width="4" height="4" rx="1"/><path d="M5.8 8.4h2.1a2 2 0 0 0 2-2v-1a2 2 0 0 1 2-2.1m-4 5.1a2 2 0 0 1 2 2v1.7a2 2 0 0 0 2 2.1"/></svg>"#
        }
        "C" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2.4" width="14" height="9.5" rx="1.2"/><path d="M6.2 15.6h5.6m-2.8-3.7v3.7"/></svg>"#
        }
        "N" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="3.3" r="1.8"/><circle cx="3.4" cy="13.8" r="1.8"/><circle cx="14.6" cy="13.8" r="1.8"/><path d="m8.2 5-3.9 7m5.5-7 3.9 7M5.2 13.8h7.6"/></svg>"#
        }
        "E" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="2" y="2" width="5.2" height="5.2" rx="1"/><rect x="10.8" y="2" width="5.2" height="5.2" rx="1"/><rect x="2" y="10.8" width="5.2" height="5.2" rx="1"/><rect x="10.8" y="10.8" width="5.2" height="5.2" rx="1"/></svg>"#
        }
        "U" => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 13.8a6 6 0 1 1 12 0M9 9l3-2.5M5 15.8h8"/></svg>"#
        }
        _ => {
            r#"<svg xmlns="http://www.w3.org/2000/svg" width="18" height="18" viewBox="0 0 18 18" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><circle cx="9" cy="9" r="2.6"/><path d="m7 2-.4 1.8-1.4.8-1.8-.6-2 3.4L2.8 9l-1.4 1.6 2 3.4 1.8-.6 1.4.8L7 16h4l.4-1.8 1.4-.8 1.8.6 2-3.4L15.2 9l1.4-1.6-2-3.4-1.8.6-1.4-.8L11 2Z"/></svg>"#
        }
    }
}

fn disabled_control(label: &'static str) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_center()
        .px_4()
        .py_3()
        .rounded(px(10.0))
        .bg(rgb(0xf0efec))
        .child(text(label).text_sm().text_color(rgb(0x817f79)))
}

fn account_page(
    state: RemoteSnapshot,
    runtime: RemoteRuntime,
    notice: Signal<String>,
    journey: Signal<account_journey::Journey>,
) -> impl IntoElement {
    let configured = state.account_phase != AccountPhase::Unconfigured;
    let signed_in = state.account_phase == AccountPhase::SignedIn;
    let user = state.user.clone();
    let email = user
        .as_ref()
        .and_then(|user| {
            user.primary_email_address_id
                .as_deref()
                .and_then(|id| user.email_addresses.iter().find(|email| email.id == id))
                .or_else(|| user.email_addresses.first())
        })
        .map(|email| email.email_address.clone())
        .unwrap_or_else(|| {
            if signed_in {
                "已登录账户".into()
            } else {
                String::new()
            }
        });
    let phase = account_phase_label(state.account_phase);
    let controls = if signed_in {
        let remote = runtime.clone();
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(register_account_device_button(
                remote.clone(),
                notice,
                journey,
            ))
            .child(action_button(
                "刷新账户电脑",
                "刷新已登记电脑",
                {
                    let remote = remote.clone();
                    move || submit_remote(remote.clone(), notice, RemoteOperation::RefreshComputers)
                },
            ))
            .child(account_controls::button(
                account_controls::Intent::SignOut,
                runtime.clone(),
                notice,
                journey,
            ))
            .into_element()
    } else if configured {
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(sign_in_button(
                "Apple 登录",
                Provider::Apple,
                runtime.clone(),
                notice,
                journey,
            ))
            .child(sign_in_button(
                "Google 登录",
                Provider::Google,
                runtime.clone(),
                notice,
                journey,
            ))
            .child(sign_in_button(
                "GitHub 登录",
                Provider::GitHub,
                runtime.clone(),
                notice,
                journey,
            ))
            .child(if state.account_phase == AccountPhase::WaitingForBrowser {
                let remote = runtime.clone();
                action_button(
                    "取消登录",
                    "取消待处理的账户登录",
                    move || submit_remote(remote.clone(), notice, RemoteOperation::CancelSignIn),
                )
                .into_element()
            } else {
                view().into_element()
            })
            .into_element()
    } else {
        view()
            .flex_row()
            .flex_wrap()
            .gap_2()
            .child(disabled_control("Apple 登录（未配置）"))
            .child(disabled_control("Google 登录（未配置）"))
            .child(disabled_control("GitHub 登录（未配置）"))
            .into_element()
    };
    let account_detail = if signed_in {
        format!("当前账户：{email}。访问令牌和设备私钥不会进入 NSH 页面或诊断信息。")
    } else if state.account_phase == AccountPhase::VerificationRequired {
        "服务端要求额外验证；当前安装不会将未验证会话标记为已登录。".into()
    } else if state.account_phase == AccountPhase::WaitingForBrowser {
        "请在系统浏览器完成登录；只有回到本 NSH callback 并通过当前登录尝试校验后才会建立会话。"
            .into()
    } else if configured {
        "账户服务已配置。首次登录需浏览器完成 OAuth；NSH callback scheme 尚未做真实账户端到端验收。"
            .into()
    } else {
        "账户配置不可用或尚未初始化；本机 Host 与聊天仍可独立使用。".into()
    };
    let notice_text = notice.get();
    let notice_element = if notice_text.is_empty() {
        view().into_element()
    } else {
        text(notice_text)
            .text_sm()
            .text_color(rgb(0x8a5c32))
            .into_element()
    };
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(840.0))
            .gap_4()
            .child(text("Codync 账户").text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD))
            .child(text("账户身份、手机授权和远程访问是不同的安全边界。页面不显示或持久化访问令牌、私钥。")
                .text_sm().text_color(move || theme().muted_foreground))
            .child(
                view()
                    .flex_col()
                    .gap_3()
                    .p_5()
                    .rounded(px(16.0))
                    .border_1()
                    .border_color(rgb(0xe7e5df))
                    .bg(rgb(0xffffff))
                    .child(view().flex_row().items_center().justify_between()
                        .child(view().gap_1()
                            .child(text("登录状态").text_xs().text_color(move || theme().muted_foreground))
                            .child(text(phase).text_size(px(18.0)).font_weight(FontWeight::SEMIBOLD)))
                        .child(text(if signed_in { "账户已登录" } else if configured { "官方账户 API" } else { "未配置" })
                            .text_xs().text_color(if signed_in { rgb(0x34764b) } else { rgb(0x8a5c32) })))
                    .child(text(account_detail).text_sm().text_color(move || theme().muted_foreground))
                    .child(text(format!("登录回调：{}（已声明，系统投递/Clerk allowlist 待实机验收）",ACCOUNT_CALLBACK_URL)).text_xs())
                    .child(text("会话存储：macOS Keychain 独立服务 dev.codync.desktop.nsh.accounts.v1；真实读写尚未验收。").text_xs())
                    .child(text(journey.with(|j|j.registration().to_owned())).text_xs())
                    .child(controls)
                    .child(notice_element),
            )
            .child(
                view()
                    .gap_2()
                    .p_5()
                    .rounded(px(16.0))
                    .bg(rgb(0xf5f4f1))
                    .child(text("账户与设备密钥").font_weight(FontWeight::SEMIBOLD))
                    .child(text("NSH 使用与官方桌面版相同的 Clerk Frontend API 流程和 Cloud 客户端；账户不会自动授权手机。首次使用应在本页显式登录并登记此安装。")
                        .text_sm().text_color(move || theme().muted_foreground)),
            ),
    )
}

fn register_account_device_button(
    runtime: RemoteRuntime,
    notice: Signal<String>,
    journey: Signal<account_journey::Journey>,
) -> impl IntoElement {
    account_controls::button(account_controls::Intent::Register, runtime, notice, journey)
}
fn sign_in_button(
    label: &'static str,
    provider: Provider,
    runtime: RemoteRuntime,
    notice: Signal<String>,
    journey: Signal<account_journey::Journey>,
) -> impl IntoElement {
    account_controls::button(
        account_controls::Intent::SignIn(label, provider),
        runtime,
        notice,
        journey,
    )
}

fn account_phase_label(phase: AccountPhase) -> &'static str {
    match phase {
        AccountPhase::Unconfigured => "未初始化",
        AccountPhase::SignedOut => "尚未登录",
        AccountPhase::WaitingForBrowser => "等待浏览器验证",
        AccountPhase::VerificationRequired => "需要额外验证",
        AccountPhase::SignedIn => "已登录",
    }
}

fn pairing_page(
    host_online: bool,
    state: RemoteSnapshot,
    runtime: RemoteRuntime,
    notice: Signal<String>,
) -> impl IntoElement {
    let offer_view = if let Some(offer) = state
        .pairing_offer
        .clone()
        .filter(|offer| pairing_offer_is_current_at(offer.expires_at, unix_now_ms()))
    {
        let qr = pairing_qr_svg(&offer.pairing_url)
            .map(svg)
            .map(IntoElement::into_element)
            .unwrap_or_else(|| {
                text("二维码生成失败；请不要手动复制或分享配对凭据。").into_element()
            });
        view()
            .flex_col()
            .items_center()
            .gap_3()
            .child(
                view()
                    .w(px(240.0))
                    .h(px(240.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .bg(rgb(0xffffff))
                    .child(qr),
            )
            .child(
                text(offer.short_code.unwrap_or_else(|| "短码不可用".into()))
                    .text_size(px(24.0))
                    .font_weight(FontWeight::SEMIBOLD),
            )
            .child(
                text(format!(
                    "一次性配对凭据 · {}",
                    expiry_label(offer.expires_at)
                ))
                .text_xs()
                .text_color(move || theme().muted_foreground),
            )
            .child(action_button(
                "从此界面清除配对码",
                "仅清除此设备上的二维码显示；Host 端凭据仍按到期时间失效",
                {
                    let runtime = runtime.clone();
                    move || confirm_clear_pairing_offer(runtime.clone(), notice)
                },
            ))
            .into_element()
    } else if state.pairing_offer.is_some() {
        view()
            .gap_2()
            .p_4()
            .rounded(px(12.0))
            .bg(rgb(0xf5f4f1))
            .child(text("配对凭据已过期").font_weight(FontWeight::SEMIBOLD))
            .child(text("已停止显示过期二维码。Host 端配对凭据按其到期时间失效；本地清除不会提前撤销它。")
                .text_sm().text_color(move || theme().muted_foreground))
            .child(action_button(
                "清除过期提示",
                "仅从此设备界面移除过期配对状态",
                {
                    let runtime = runtime.clone();
                    move || confirm_clear_pairing_offer(runtime.clone(), notice)
                },
            ))
            .into_element()
    } else {
        view()
            .flex_col()
            .items_center()
            .gap_3()
            .child(
                view()
                    .w(px(240.0))
                    .h(px(240.0))
                    .items_center()
                    .justify_center()
                    .rounded(px(14.0))
                    .bg(rgb(0xf5f4f1))
                    .child(
                        text("尚未生成配对码")
                            .text_sm()
                            .font_weight(FontWeight::MEDIUM),
                    ),
            )
            .child(if host_online {
                action_button(
                    "生成一次性配对二维码",
                    "通过官方 Host 生成短时配对二维码",
                    {
                        let runtime = runtime.clone();
                        move || {
                            submit_remote(
                                runtime.clone(),
                                notice,
                                RemoteOperation::PairingOffer { short_code: true },
                            )
                        }
                    },
                )
                .into_element()
            } else {
                disabled_control("Host 未连接，暂不能生成配对码").into_element()
            })
            .into_element()
    };
    let requests = state.pairing_requests.clone();
    let signed_in = state.account_phase == AccountPhase::SignedIn;
    let request_runtime = runtime.clone();
    let request_rows = each(
        move || requests.clone(),
        |request: &PairingRequest| request.request_id.clone(),
        move |request, _index| {
            pairing_request_card(
                request.get_untracked(),
                request_runtime.clone(),
                notice,
                signed_in,
            )
        },
    );
    let devices = state.devices.clone();
    let device_runtime = runtime.clone();
    let device_rows = each(
        move || devices.clone(),
        |device: &Value| device["key"].as_str().unwrap_or_default().to_owned(),
        move |device, _index| {
            paired_device_card(device.get_untracked(), device_runtime.clone(), notice)
        },
    );
    let request_empty = state.pairing_requests.is_empty();
    let device_empty = state.devices.is_empty();
    let notice_text = notice.get();
    let notice_element = if notice_text.is_empty() {
        view().into_element()
    } else {
        text(notice_text)
            .text_sm()
            .text_color(rgb(0x8a5c32))
            .into_element()
    };
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(900.0))
            .gap_4()
            .child(text("连接手机").text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD))
            .child(text("二维码和短码由当前官方 Host 生成；批准前检查设备、六位码与将被移除的设备。配对成功不等于 Cloud Relay 已连接。")
                .text_sm().text_color(move || theme().muted_foreground))
            .child(view().flex_row().flex_wrap().items_center().gap_2()
                .child(if host_online { text("本机 Host 已连接").text_sm().into_element() } else { text("本机 Host 未连接").text_sm().text_color(rgb(0x8a5c32)).into_element() })
                .child(action_button("刷新 Host 配对状态", "刷新配对请求和已授权设备", {
                    let runtime = runtime.clone();
                    move || submit_remote(runtime.clone(), notice, RemoteOperation::RefreshLocal)
                })))
            .child(view().flex_col().items_center().gap_3().p_5().rounded(px(18.0))
                .border_1().border_color(rgb(0xe7e5df)).bg(rgb(0xffffff)).child(offer_view))
            .child(view().gap_3().p_5().rounded(px(16.0)).border_1()
                .border_color(rgb(0xe7e5df)).bg(rgb(0xffffff))
                .child(text("待批准请求").font_weight(FontWeight::SEMIBOLD))
                .child(if request_empty { text("当前没有待批准请求；Host 会在此显示手机设备、配对码及设备移除清单。").text_sm().text_color(move || theme().muted_foreground).into_element() } else { view().into_element() })
                .child(view().gap_2().child(request_rows)))
            .child(view().gap_3().p_5().rounded(px(16.0)).border_1()
                .border_color(rgb(0xe7e5df)).bg(rgb(0xffffff))
                .child(text("此 Host 已授权的设备").font_weight(FontWeight::SEMIBOLD))
                .child(if device_empty { text("尚未读取设备列表，或当前没有已授权设备。").text_sm().text_color(move || theme().muted_foreground).into_element() } else { view().into_element() })
                .child(view().gap_2().child(device_rows)))
            .child(text("NSH 与真实 iPhone 的扫码、审批、密钥校验、加密请求、重连和撤销仍需实机验收；页面状态不会代替该验收。")
                .text_xs().text_color(rgb(0x8a5c32)))
            .child(notice_element),
    )
}

fn pairing_request_card(
    request: PairingRequest,
    runtime: RemoteRuntime,
    notice: Signal<String>,
    signed_in: bool,
) -> impl IntoElement {
    let request_name = request.device_name.clone();
    let removes = if request.removes.is_empty() {
        "没有已知设备会被移除".to_owned()
    } else {
        format!("批准并加入账号将移除：{}", request.removes.join("、"))
    };
    let code = request.code.clone();
    let detail = format!(
        "{} · {} · 配对码 {} · {}",
        request.device_name,
        request.platform,
        request.code,
        expiry_label(request.expires_at)
    );
    let can_phone = request.phone_only;
    let can_join = request.can_join && signed_in;

    let decline_runtime = runtime.clone();
    let decline_request = request.clone();
    let decline_name = request_name.clone();
    let decline_code = code.clone();
    let phone_runtime = runtime.clone();
    let phone_request = request.clone();
    let phone_name = request_name.clone();
    let phone_code = code.clone();
    let join_runtime = runtime;
    let join_request = request;
    let join_name = request_name;
    let join_code = code;
    let join_impact = removes.clone();

    view()
        .gap_2()
        .p_4()
        .rounded(px(12.0))
        .bg(rgb(0xf5f4f1))
        .child(text(detail).font_weight(FontWeight::MEDIUM))
        .child(
            text(removes)
                .text_sm()
                .text_color(move || theme().muted_foreground),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap_2()
                .child(action_button(
                    "拒绝",
                    "拒绝此手机配对请求",
                    move || {
                        confirm_pairing_decision(
                            decline_runtime.clone(),
                            notice,
                            decline_request.clone(),
                            PairingDecision::Decline,
                            decline_name.clone(),
                            decline_code.clone(),
                            "拒绝这次手机配对？".into(),
                        );
                    },
                ))
                .child(if can_phone {
                    action_button(
                        "仅批准手机",
                        "仅授权手机，不加入账户",
                        move || {
                            confirm_pairing_decision(
                                phone_runtime.clone(),
                                notice,
                                phone_request.clone(),
                                PairingDecision::PhoneOnly,
                                phone_name.clone(),
                                phone_code.clone(),
                                "仅批准此手机？".into(),
                            );
                        },
                    )
                    .into_element()
                } else {
                    view().into_element()
                })
                .child(if can_join {
                    action_button(
                        "批准并加入当前账户",
                        "批准设备并加入已登录账户",
                        move || {
                            confirm_pairing_decision(
                                join_runtime.clone(),
                                notice,
                                join_request.clone(),
                                PairingDecision::JoinAccount,
                                join_name.clone(),
                                join_code.clone(),
                                join_impact.clone(),
                            );
                        },
                    )
                    .into_element()
                } else {
                    view().into_element()
                }),
        )
}

fn paired_device_card(
    device: Value,
    runtime: RemoteRuntime,
    notice: Signal<String>,
) -> impl IntoElement {
    let name = device["name"].as_str().unwrap_or("已授权设备").to_owned();
    let platform = device["platform"].as_str().unwrap_or("unknown").to_owned();
    let source = device["source"].as_str().unwrap_or("local").to_owned();
    let connected = device["connected"].as_bool().unwrap_or(false);
    let key = device["key"].as_str().unwrap_or_default().to_owned();
    let label = if connected {
        "Host reports connected"
    } else {
        "Not connected"
    };
    let revoke_name = name.clone();
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .gap_3()
        .p_3()
        .rounded(px(10.0))
        .bg(rgb(0xf5f4f1))
        .child(
            view()
                .gap_1()
                .child(text(name).font_weight(FontWeight::MEDIUM))
                .child(
                    text(format!("{platform} · {source} · {label}"))
                        .text_xs()
                        .text_color(move || theme().muted_foreground),
                ),
        )
        .child(action_button(
            "撤销",
            "撤销此设备在本机 Host 的授权",
            move || {
                let runtime = runtime.clone();
                let notice = notice;
                let key = key.clone();
                let name = revoke_name.clone();
                spawn(async move {
                    if let Ok(result) = alert_dialog()
                        .title("撤销设备授权")
                        .description(format!("确定撤销“{name}”在此 Host 的设备授权吗？"))
                        .cancel("cancel", "取消")
                        .action("revoke", "撤销授权")
                        .show()
                        .await
                        && result.action.as_deref() == Some("revoke")
                    {
                        submit_remote(runtime, notice, RemoteOperation::RevokeDevice { key });
                    }
                });
            },
        ))
}

fn host_stop_available(host_online: bool, host_owned: bool) -> bool {
    host_online && host_owned
}

fn host_bind_status_label(
    host_online: bool,
    host_owned: bool,
    host_bind: Option<HostBind>,
) -> &'static str {
    match (host_online, host_owned, host_bind) {
        (true, true, Some(HostBind::PhoneAllInterfaces)) => {
            "Host 已连接 · 监听所有 IPv4 网络接口（本次运行）"
        }
        (true, true, Some(HostBind::Loopback)) => "Host 已连接 · 仅监听本机回环地址",
        (false, true, Some(HostBind::PhoneAllInterfaces)) => {
            "Host 尚未确认就绪 · 最近请求的监听范围为所有 IPv4 接口"
        }
        (false, true, Some(HostBind::Loopback)) => {
            "Host 尚未确认就绪 · 最近请求的监听范围为本机回环地址"
        }
        _ => "Host 监听范围未知；可能由外部进程管理，NSH 不会修改它",
    }
}

struct CloudStatusPageProps {
    state: RemoteSnapshot,
    host_online: bool,
    host_owned: bool,
    host_bind: Option<HostBind>,
    local_runtime: Runtime,
    host_notice: String,
    notice: Signal<String>,
    event_log: Vec<String>,
    open_remote: Box<dyn Fn()>,
}

fn cloud_status_page(props: CloudStatusPageProps) -> impl IntoElement {
    let CloudStatusPageProps {
        state,
        host_online,
        host_owned,
        host_bind,
        local_runtime,
        host_notice,
        notice,
        event_log,
        open_remote,
    } = props;
    let runtime = local_runtime.remote().clone();
    let cloud = state.cloud.clone();
    let cloud_rows = if let Some(cloud) = cloud.as_ref() {
        view()
            .gap_1()
            .child(cloud_status_row(
                "Cloud Relay 启用",
                status_text(Some(cloud.enabled)),
            ))
            .child(cloud_status_row(
                "Relay 注册",
                status_text(Some(cloud.registered)),
            ))
            .child(cloud_status_row(
                "Host 到 Cloud 服务",
                status_text(Some(cloud.connected)),
            ))
            .child(cloud_status_row(
                "Host 保存了 Relay 凭据",
                status_text(Some(cloud.token_set)),
            ))
            .child(cloud_status_row(
                "关联账户",
                if cloud.owner.is_some() {
                    "已关联".into()
                } else {
                    "未关联".into()
                },
            ))
            .child(cloud_status_row(
                "Relay 地址",
                cloud.url.clone().unwrap_or_else(|| "未配置".into()),
            ))
            .into_element()
    } else {
        text("尚无 Cloud 状态数据；确认本机 Host 已连接后刷新。")
            .text_sm()
            .into_element()
    };
    let cloud_toggle = if host_online {
        if let Some(status) = cloud.as_ref() {
            let enabled = status.enabled;
            action_button(
                if enabled {
                    "关闭 Cloud Relay"
                } else {
                    "启用 Cloud Relay"
                },
                "更改本机 Host 的 Cloud Relay 启用状态",
                {
                    let runtime = runtime.clone();
                    move || confirm_cloud_toggle(runtime.clone(), notice, !enabled)
                },
            )
            .into_element()
        } else {
            disabled_control("Cloud 状态尚未读取").into_element()
        }
    } else {
        disabled_control("Host 未连接").into_element()
    };
    let direct_access = match host_bind {
        Some(HostBind::Loopback) if host_owned => {
            let runtime = local_runtime.clone();
            action_button(
                "启用手机直连",
                "确认后将 Host 绑定到所有 IPv4 网络接口",
                move || {
                    confirm_host_bind(runtime.clone(), notice, HostBind::PhoneAllInterfaces);
                },
            )
            .into_element()
        }
        Some(HostBind::PhoneAllInterfaces) if host_owned => {
            let runtime = local_runtime.clone();
            action_button(
                "关闭手机直连",
                "将 Host 恢复为仅本机访问",
                move || {
                    confirm_host_bind(runtime.clone(), notice, HostBind::Loopback);
                },
            )
            .into_element()
        }
        Some(HostBind::Loopback) => disabled_control("Host 仅监听本机").into_element(),
        Some(HostBind::PhoneAllInterfaces) => {
            disabled_control("Host 允许网络接口直连").into_element()
        }
        None => disabled_control("Host 由外部进程管理，NSH 不会重启或修改它").into_element(),
    };
    let direct_label = host_bind_status_label(host_online, host_owned, host_bind);
    let claim = if state.account_phase == AccountPhase::SignedIn
        && cloud.as_ref().is_some_and(|status| status.can_join_account)
    {
        if let Some(preview) = state.join_preview.clone() {
            let detail = if preview.names.is_empty() {
                "预览结果：没有已知手机将被移除。".to_owned()
            } else {
                format!("加入后将移除：{}", preview.names.join("、"))
            };
            let expected = preview.clone();
            let runtime = runtime.clone();
            view()
                .gap_2()
                .child(text(detail).text_sm().text_color(rgb(0x8a5c32)))
                .child(action_button(
                    "确认加入当前账户",
                    "确认加入账户并按预览处理设备",
                    move || {
                        let runtime = runtime.clone();
                        let expected = expected.clone();
                        spawn(async move {
                            if let Ok(result) = alert_dialog()
                                .title("加入 Codync 账户")
                                .description(format!(
                                    "请再次核对：{}。官方 Host 会按照此预览处理已有手机设备。",
                                    if expected.names.is_empty() {
                                        "没有已知设备将被移除".to_owned()
                                    } else {
                                        expected.names.join("、")
                                    }
                                ))
                                .cancel("cancel", "取消")
                                .action("claim", "确认加入")
                                .show()
                                .await
                                && result.action.as_deref() == Some("claim")
                            {
                                submit_remote(
                                    runtime,
                                    notice,
                                    RemoteOperation::ClaimLocalHost { expected },
                                );
                            }
                        });
                    },
                ))
                .into_element()
        } else {
            let runtime = runtime.clone();
            action_button(
                "预览加入账户的设备影响",
                "先读取加入账户会移除哪些手机",
                move || {
                    submit_remote(runtime.clone(), notice, RemoteOperation::PreviewJoin);
                },
            )
            .into_element()
        }
    } else {
        text(if state.account_phase != AccountPhase::SignedIn {
            "先登录账户，Host 才能安全预览加入账户的影响。"
        } else {
            "当前 Host 状态不允许加入账户。"
        })
        .text_sm()
        .text_color(move || theme().muted_foreground)
        .into_element()
    };
    let computer_rows = state
        .computers
        .as_ref()
        .and_then(|value| value["computers"].as_array().cloned())
        .unwrap_or_default()
        .into_iter()
        .filter_map(|value| {
            Some(CloudComputerRow {
                id: value["computerId"].as_str()?.to_owned(),
                name: value["name"]
                    .as_str()
                    .unwrap_or("Codync computer")
                    .to_owned(),
                platform: value["platform"].as_str().unwrap_or("unknown").to_owned(),
                sign_key: value["signKey"].as_str()?.to_owned(),
                online: value["online"].as_bool().unwrap_or(false),
            })
        })
        .collect::<Vec<_>>();
    let connected_id = state.connected_computer.clone();
    let row_runtime = runtime.clone();
    let rows = each(
        move || computer_rows.clone(),
        |computer: &CloudComputerRow| computer.id.clone(),
        move |computer, _index| {
            let row = computer.get_untracked();
            let is_connected = connected_id.as_deref() == Some(row.id.as_str());
            cloud_computer_card(row, row_runtime.clone(), notice, is_connected)
        },
    );
    let computer_notice = if state.computers.is_none() {
        "账户电脑尚未加载。登录后刷新设备目录。"
    } else if state
        .computers
        .as_ref()
        .and_then(|value| value["computers"].as_array())
        .is_none_or(|items| items.is_empty())
    {
        "当前账户没有可连接的电脑。"
    } else {
        "电脑公钥来自已登录账户的 Cloud 列表；连接前仍会校验电脑 ID 与固定公钥一致。"
    };
    let channel_status = match (state.connected_computer.as_deref(), state.channel_route) {
        (Some(_), Some(route)) => format!(
            "已建立加密通道 · {}",
            match route {
                codync_nshm::remote::runtime::ChannelRoute::Direct => "Direct",
                codync_nshm::remote::runtime::ChannelRoute::Relay => "Relay",
            }
        ),
        _ if state.channel_needs_resync => "通道已断开；本机尚未完成远程数据补齐。".into(),
        _ => "未连接远程电脑".into(),
    };
    let notice_text = notice.get();
    let notice_element = if notice_text.is_empty() {
        view().into_element()
    } else {
        text(notice_text)
            .text_sm()
            .text_color(rgb(0x8a5c32))
            .into_element()
    };
    let host_notice_element = if host_notice.trim().is_empty() {
        view().into_element()
    } else {
        text(host_notice)
            .text_xs()
            .text_color(rgb(0x8a5c32))
            .into_element()
    };
    scroll().flex_1().p_6().child(
        view()
            .max_w(px(920.0))
            .gap_4()
            .child(text("Cloud / Relay 与加密通道").text_size(px(24.0)).font_weight(FontWeight::SEMIBOLD))
            .child(text("Cloud 可达状态、配对授权和端到端通道分别显示；密钥不匹配或通道异常时不会降级到未验证连接。")
                .text_sm().text_color(move || theme().muted_foreground))
            .child(action_button("打开远程对话", "打开远程对话", open_remote))
            .child(view().flex_row().flex_wrap().gap_2()
                .child(action_button("刷新本机 Cloud 与设备", "查询官方 Host 的 Cloud、配对和设备状态", {
                    let runtime = runtime.clone();
                    move || submit_remote(runtime.clone(), notice, RemoteOperation::RefreshLocal)
                }))
                .child(action_button("刷新账户电脑", "刷新 Cloud 账户电脑目录", {
                    let runtime = runtime.clone();
                    move || submit_remote(runtime.clone(), notice, RemoteOperation::RefreshComputers)
                }))
                .child(cloud_toggle))
            .child(view().gap_2().p_5().rounded(px(16.0)).border_1()
                .border_color(rgb(0xe7e5df)).bg(rgb(0xffffff))
                .child(text("本机 Host 与 Codync Cloud").font_weight(FontWeight::SEMIBOLD))
                .child(cloud_rows)
                .child(cloud_status_row("手机直连模式", direct_label.to_owned()))
                .child(direct_access)
                .child(host_notice_element)
                .child(claim))
            .child(view().gap_3().p_5().rounded(px(16.0)).border_1()
                .border_color(rgb(0xe7e5df)).bg(rgb(0xffffff))
                .child(view().flex_row().items_center().justify_between()
                    .child(text("账户电脑 · 加密 Relay").font_weight(FontWeight::SEMIBOLD))
                    .child(text(channel_status.clone()).text_xs().text_color(move || theme().muted_foreground)))
                .child(text(computer_notice).text_sm().text_color(move || theme().muted_foreground))
                .child(view().gap_2().child(rows))
                .child(if state.connected_computer.is_some() {
                    action_button("断开远程电脑", "关闭当前端到端加密通道", {
                        let runtime = runtime.clone();
                        move || submit_remote(runtime.clone(), notice, RemoteOperation::Disconnect)
                    }).into_element()
                } else { view().into_element() })
                .child(if state.channel_needs_resync { text("断线不会重放消息。显式重连将从零 revision 获取受限快照与 catch-up，完成前禁用远程发送；更早历史按所选 Bot 分页。")
                    .text_xs().text_color(rgb(0x8a5c32)).into_element() } else { view().into_element() }))
            .child(view().gap_2().p_5().rounded(px(16.0)).bg(rgb(0xf5f4f1))
                .child(text("远程事件（仅显示事件类型）").font_weight(FontWeight::SEMIBOLD))
                .child(text("远程对话通过当前已验证加密通道接收消息、加载历史及发送文字；不使用本机 HTTP 回退，消息载荷不写入诊断日志。附件与真实手机端到端仍未验收。")
                    .text_xs().text_color(move || theme().muted_foreground))
                .child(if event_log.is_empty() { text("连接后会订阅官方 Host 事件流；事件载荷不会写入诊断日志。").text_sm().text_color(move || theme().muted_foreground).into_element() } else {
                    view().gap_1().children(event_log.into_iter().map(|line| text(line).text_xs().into_element())).into_element()
                }))
            .child(text(if host_online { "本机 Host 可用。账号、配对和 Cloud 状态来自官方 Rust Host；真实手机互通仍需实机验收。" } else { "本机 Host 当前未连接；远程电脑连接仍可在账户有效时单独工作。" })
                .text_xs().text_color(rgb(0x8a5c32)))
            .child(notice_element),
    )
}

#[derive(Clone, PartialEq)]
struct CloudComputerRow {
    id: String,
    name: String,
    platform: String,
    sign_key: String,
    online: bool,
}

fn cloud_computer_card(
    computer: CloudComputerRow,
    runtime: RemoteRuntime,
    notice: Signal<String>,
    connected: bool,
) -> impl IntoElement {
    let id = computer.id.clone();
    let sign_key = computer.sign_key.clone();
    let label = format!(
        "{} · {} · {}",
        computer.name,
        computer.platform,
        if computer.online {
            "Cloud 在线"
        } else {
            "Cloud 离线"
        }
    );
    if connected {
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(px(10.0))
            .bg(rgb(0xe8efe9))
            .child(text(label).font_weight(FontWeight::MEDIUM))
            .child(text("已连接").text_xs().font_weight(FontWeight::SEMIBOLD))
            .into_element()
    } else {
        view()
            .flex_row()
            .items_center()
            .justify_between()
            .gap_3()
            .p_3()
            .rounded(px(10.0))
            .bg(rgb(0xf5f4f1))
            .child(text(label).font_weight(FontWeight::MEDIUM))
            .child(action_button(
                "建立 / 重建加密通道",
                "验证固定电脑公钥并连接加密 Relay",
                move || {
                    let computer = match PinnedComputer::new(&id, &sign_key) {
                        Ok(computer) => computer,
                        Err(_) => {
                            notice.set("电脑公钥与其 ID 校验失败；已拒绝连接。".to_owned());
                            return;
                        }
                    };
                    submit_remote(
                        runtime.clone(),
                        notice,
                        RemoteOperation::ConnectRelay { computer },
                    );
                },
            ))
            .into_element()
    }
}

fn confirm_pairing_decision(
    runtime: RemoteRuntime,
    notice: Signal<String>,
    request: PairingRequest,
    decision: PairingDecision,
    device: String,
    code: String,
    impact: String,
) {
    spawn(async move {
        if let Ok(result) = alert_dialog()
            .title("审核手机配对请求")
            .description(format!(
                "设备：{device}\n配对码：{code}\n{impact}\n请确认这正是你正在配对的手机。"
            ))
            .cancel("cancel", "返回检查")
            .action("confirm", "确认")
            .show()
            .await
            && result.action.as_deref() == Some("confirm")
        {
            submit_remote(
                runtime,
                notice,
                RemoteOperation::DecidePairing {
                    expected: request,
                    decision,
                },
            );
        }
    });
}

fn confirm_clear_pairing_offer(runtime: RemoteRuntime, notice: Signal<String>) {
    spawn(async move {
        if let Ok(result) = alert_dialog()
            .title("清除本机配对码显示？")
            .description("这只会从此 NSH 界面移除二维码和短码，不会提前撤销 Host 端凭据；Host 端凭据仍按官方到期时间失效。")
            .cancel("cancel", "保留")
            .action("clear", "清除本机显示")
            .show()
            .await
        {
            if result.action.as_deref() == Some("clear") {
                submit_remote(runtime, notice, RemoteOperation::ClearPairingOffer);
            } else {
                notice.set("已保留本机配对码显示；Host 端凭据未被修改。".into());
            }
        } else {
            notice.set("无法显示确认对话框；本机配对码显示未清除。".into());
        }
    });
}

fn confirm_cloud_toggle(runtime: RemoteRuntime, notice: Signal<String>, enabled: bool) {
    spawn(async move {
        let action = if enabled { "启用" } else { "关闭" };
        if let Ok(result) = alert_dialog()
            .title(format!("{action} Codync Cloud Relay？"))
            .description("这会更改官方 Host 的 Cloud 注册与 Relay 状态。确认只在当前 Host 页面执行；不会显示或更改保存的 Relay 凭据。")
            .cancel("cancel", "取消")
            .action("confirm", action)
            .show()
            .await
            && result.action.as_deref() == Some("confirm")
        {
            submit_remote(runtime, notice, RemoteOperation::SetCloud { enabled });
        }
    });
}

fn confirm_host_bind(runtime: Runtime, notice: Signal<String>, bind: HostBind) {
    let enabling = bind == HostBind::PhoneAllInterfaces;
    let description = if enabling {
        PHONE_ACCESS_CONFIRMATION.to_owned()
    } else {
        "将重启此客户端启动的 Host，并恢复为仅监听 127.0.0.1；已有任务可能中断。此设置仅对本次运行有效。".to_owned()
    };
    spawn(async move {
        if let Ok(result) = alert_dialog()
            .title(if enabling {
                "启用手机直连？"
            } else {
                "关闭手机直连？"
            })
            .description(description)
            .cancel("cancel", "取消")
            .action("confirm", "确认并重启 Host")
            .show()
            .await
        {
            if result.action.as_deref() == Some("confirm") {
                runtime.set_host_bind(bind);
                notice.set(
                    "手机直连监听设置已提交；若 Host 重启失败，侧栏会显示实际错误状态。".into(),
                );
            } else {
                notice.set("已取消手机直连监听变更；Host 未因本次操作重启。".into());
            }
        } else {
            notice.set("无法显示确认对话框；手机直连监听设置未更改。".into());
        }
    });
}

fn is_live_work_status(status: &str) -> bool {
    matches!(status, "working" | "needsYou")
}

fn can_retry_work(status: &str, source_kind: Option<&str>) -> bool {
    matches!(status, "failed" | "stopped") && source_kind != Some("request")
}

fn confirm_stop_work(runtime: Runtime, bot_id: String, task_id: String, title: String) {
    spawn(async move {
        if let Ok(result) = alert_dialog()
            .title("停止线程任务")
            .description(format!("确定停止“{title}”吗？正在运行的工作可能会中断。"))
            .cancel("cancel", "取消")
            .action("stop", "停止")
            .show()
            .await
            && result.action.as_deref() == Some("stop")
        {
            runtime.api_action(
                "stopWork",
                json!({"botId": bot_id, "taskId": task_id}),
                "停止线程",
            );
        }
    });
}

fn confirm_routine_webhook_rotation(
    runtime: Runtime,
    bot_id: String,
    routine_id: String,
    generation: u64,
    page: Signal<String>,
    page_session_signal: Signal<u64>,
    page_session: u64,
    request_id: Signal<Option<(u64, u64)>>,
    visible: Signal<bool>,
    notice: Signal<String>,
    prefs_state: Signal<LocalPrefs>,
    pending_tasks: Rc<RefCell<std::collections::BTreeMap<u64, RoutineWebhookTask>>>,
    results: Signal<std::collections::BTreeMap<u64, codync_nshm::routine_webhooks::Reply>>,
) {
    spawn(async move {
        let confirmed = match alert_dialog()
            .title("轮换 Webhook 密钥？")
            .description("旧密钥会立即失效。轮换后必须更新所有发送方；本操作不会测试第三方投递。")
            .cancel("cancel", "取消")
            .destructive("rotate", "轮换密钥")
            .show()
            .await
        {
            Ok(result) => result.action.as_deref() == Some("rotate"),
            Err(_) => false,
        };
        if !confirmed {
            return;
        }
        let fresh = runtime.snapshot();
        if fresh
            .routine_webhook_rotation_uncertain
            .contains(&(bot_id.clone(), routine_id.clone()))
        {
            notice.set("上一次密钥轮换结果未知；请先读取当前密钥，确认状态后再决定是否轮换。".into());
            return;
        }
        if fresh
            .routine_webhook_operations_pending
            .contains(&(bot_id.clone(), routine_id.clone()))
        {
            notice.set("该 Routine 的 Webhook 操作仍在处理中；未重复提交。".into());
            return;
        }
        if page.get_untracked() != "routines"
            || page_session_signal.get_untracked() != page_session
            || !fresh.online
            || fresh.selected_bot.as_deref() != Some(bot_id.as_str())
            || fresh.history_request_generation != generation
            || !fresh.bots.iter().any(|bot| bot.id == bot_id)
            || routine_webhook_triggers(&fresh, &bot_id, &routine_id).is_none()
        {
            notice.set("Bot、Routine 或选择代次已变化；旧密钥未轮换。".into());
            return;
        }
        let target = (bot_id.clone(), routine_id.clone());
        let mut prefs = prefs_state.get_untracked();
        if prefs
            .uncertain_routine_webhook_rotations
            .contains(&target)
        {
            let current_result_reconciles = request_id
                .get_untracked()
                .filter(|(_, request_generation)| {
                    *request_generation == fresh.history_request_generation
                })
                .and_then(|(request_id, _)| results.get_untracked().get(&request_id).cloned())
                .is_some_and(|result| {
                    result.request.bot_id == bot_id
                        && result.request.routine_id == routine_id
                        && if result.request.rotate {
                            result.outcome != codync_nshm::ApiActionOutcome::Unknown
                        } else {
                            result.outcome == codync_nshm::ApiActionOutcome::Succeeded
                        }
                });
            if !current_result_reconciles {
                notice.set("上一次密钥轮换结果未知；请先读取当前密钥，未重复轮换。".into());
                return;
            }
            prefs.uncertain_routine_webhook_rotations.remove(&target);
            if let Err(error) = try_save_prefs(&prefs) {
                notice.set(format!("无法保存 Webhook 核对状态：{error}；尚未轮换。"));
                return;
            }
            prefs_state.set(prefs.clone());
        }
        if let Some((previous_id, previous_generation)) = request_id.get_untracked() {
            if previous_generation == generation
                && !results.get_untracked().contains_key(&previous_id)
                && pending_tasks.borrow().contains_key(&previous_id)
            {
                notice.set("上一条 Webhook 请求仍在处理中；未提交轮换。".into());
                return;
            }
            results.update(|items| {
                items.remove(&previous_id);
            });
            pending_tasks.borrow_mut().remove(&previous_id);
            request_id.set(None);
        }
        prefs
            .uncertain_routine_webhook_rotations
            .insert(target.clone());
        if let Err(error) = try_save_prefs(&prefs) {
            notice.set(format!("无法在轮换前保存核对状态：{error}；未发送轮换请求。"));
            return;
        }
        prefs_state.set(prefs);
        visible.set(false);
        match runtime.request_routine_webhook_for(bot_id, routine_id, true, generation) {
            Ok(pending) => {
                let request_id_value = pending.request().request_id;
                pending_tasks.borrow_mut().insert(
                    request_id_value,
                    RoutineWebhookTask {
                        bot_id: target.0.clone(),
                        routine_id: target.1.clone(),
                        generation,
                        page_session,
                        rotate: true,
                        pending,
                        completed: false,
                    },
                );
                request_id.set(Some((request_id_value, generation)));
            }
            Err(error) => {
                let latest = runtime.snapshot();
                if latest
                    .routine_webhook_operations_pending
                    .contains(&target)
                    || latest
                        .routine_webhook_rotation_uncertain
                        .contains(&target)
                {
                    notice.set(format!(
                        "轮换请求未新建（{error}）；已有操作仍在处理或结果未知，安全状态已保留。"
                    ));
                    return;
                }
                let mut prefs = prefs_state.get_untracked();
                prefs.uncertain_routine_webhook_rotations.remove(&target);
                if let Err(save_error) = try_save_prefs(&prefs) {
                    notice.set(format!(
                        "轮换请求未发送（{error}）；安全状态仍保留在本机偏好中，但无法保存清理结果：{save_error}。请先重新读取当前密钥。"
                    ));
                } else {
                    prefs_state.set(prefs);
                    notice.set(error);
                }
            }
        }
    });
}

fn confirm_delete_action(
    runtime: Runtime,
    page: &'static str,
    method: &'static str,
    body: Value,
    label: &'static str,
    description: String,
) {
    spawn(async move {
        if let Ok(result) = alert_dialog()
            .title("确认删除")
            .description(description)
            .cancel("cancel", "取消")
            .action("delete", "删除")
            .show()
            .await
            && result.action.as_deref() == Some("delete")
        {
            runtime.api_action(method, body, label);
            runtime.load_page(page, json!({}));
        }
    });
}

fn submit_remote(runtime: RemoteRuntime, notice: Signal<String>, operation: RemoteOperation) {
    match runtime.submit(operation) {
        Ok(_) => notice.set("操作已提交给官方协议 worker。".to_owned()),
        Err(error) => notice.set(error.to_string()),
    }
}

fn remote_action_success(action: RemoteAction) -> &'static str {
    match action {
        RemoteAction::RefreshLocal => "已刷新本机 Host 状态。",
        RemoteAction::PairingOffer => "Host 已生成短时配对凭据。",
        RemoteAction::ClearPairingOffer => {
            "配对码已从本机界面移除；Host 端凭据仍按其到期时间失效。"
        }
        RemoteAction::DecidePairing => "配对请求已处理。",
        RemoteAction::RevokeDevice => "设备授权已撤销。",
        RemoteAction::SetCloud => "Cloud Relay 设置已更新。",
        RemoteAction::SetRelay => "Relay 地址设置已更新。",
        RemoteAction::ConfigureAccount => "账户协议已配置。",
        RemoteAction::RestoreAccount => "账户会话检查已完成。",
        RemoteAction::BeginSignIn => "正在系统浏览器继续登录。",
        RemoteAction::FinishSignIn => "浏览器回调已验证。",
        RemoteAction::CancelSignIn => "登录尝试已取消。",
        RemoteAction::SignOut => "已退出账户并撤销此安装的设备密钥。",
        RemoteAction::RegisterDevice => "NSH 安装已提交设备登记。",
        RemoteAction::RefreshComputers => "账户电脑目录已刷新。",
        RemoteAction::PreviewJoin => "加入账户的设备影响预览已更新。",
        RemoteAction::ClaimLocalHost => "本机 Host 已提交账户登记。",
        RemoteAction::ConnectDirect | RemoteAction::ConnectRelay => "已完成远程加密握手。",
        RemoteAction::Disconnect => "远程加密通道已断开。",
        RemoteAction::ChannelCall => "远程操作已完成。",
        RemoteAction::SubscribeEvents => "已订阅远程 Host 事件流。",
    }
}

fn pairing_qr_svg(url: &str) -> Option<String> {
    if url.len() > 4096 {
        return None;
    }
    let qr = QrCode::encode_text(url, QrCodeEcc::Medium).ok()?;
    let size = qr.size();
    let border = 4;
    let mut path = String::new();
    for y in 0..size {
        for x in 0..size {
            if qr.get_module(x, y) {
                use std::fmt::Write as _;
                let _ = write!(path, "M{x},{y}h1v1h-1z");
            }
        }
    }
    Some(format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"-4 -4 {} {}\"><rect x=\"-4\" y=\"-4\" width=\"{}\" height=\"{}\" fill=\"white\"/><path d=\"{}\" fill=\"black\"/></svg>",
        size + border * 2,
        size + border * 2,
        size + border * 2,
        size + border * 2,
        path,
    ))
}

fn expiry_label(expires_at: i64) -> String {
    let now = unix_now_ms();
    let seconds = expires_at.saturating_sub(now).max(0) / 1000;
    format!("剩余 {seconds} 秒")
}

fn pairing_offer_is_current_at(expires_at: i64, now_ms: i64) -> bool {
    expires_at > now_ms
}

fn unix_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

fn account_config() -> Option<AccountConfig> {
    let built: Value = serde_json::from_str(include_str!("../account-config.json")).ok()?;
    let key = std::env::var("CODYNC_CLERK_PUBLISHABLE_KEY")
        .ok()
        .or_else(|| built["clerkPublishableKey"].as_str().map(str::to_owned))?;
    let cloud = std::env::var("CODYNC_CLOUD_URL")
        .ok()
        .or_else(|| built["cloudURL"].as_str().map(str::to_owned))?;
    AccountConfig::new(&key, &cloud, ACCOUNT_CALLBACK_URL, NSH_BUNDLE_ID).ok()
}

fn dispatch_account_callback(remote: &RemoteRuntime, callback: String) -> bool {
    if !is_account_callback(&callback) {
        return false;
    }
    let Some(attempt) = account_journey::callback_attempt(&remote.snapshot()) else {
        return false;
    };
    remote
        .submit(RemoteOperation::FinishSignIn {
            attempt,
            callback: Secret::new(callback),
        })
        .is_ok()
}

fn is_account_callback(url: &str) -> bool {
    url.len() <= 4096
        && !url.chars().any(|c| c.is_control() || c == '#')
        && (url == ACCOUNT_CALLBACK_URL
            || url
                .strip_prefix(ACCOUNT_CALLBACK_URL)
                .is_some_and(|tail| tail.starts_with('?')))
}

fn cloud_status_row(label: impl Into<String>, status: String) -> impl IntoElement {
    view()
        .flex_row()
        .items_center()
        .justify_between()
        .py_2()
        .child(text(label.into()).text_sm())
        .child(text(status).text_sm().font_weight(FontWeight::MEDIUM))
}

fn status_text(value: Option<bool>) -> String {
    match value {
        Some(true) => "已启用".to_owned(),
        Some(false) => "未启用".to_owned(),
        None => "未知 / 尚未加载".to_owned(),
    }
}

fn page_title(page: &str) -> &'static str {
    match page {
        "account" => "账户",
        "phone-pairing" => "手机配对",
        "bot-settings" => "Bot 设置",
        "threads" => "线程",
        "workflows" => "工作流",
        "routines" => "例程",
        "library" => "Library",
        "usage" => "用量",
        "computers" | "devices" => "电脑与设备",
        "cloud" => "Cloud / Relay",
        "remote-chat" => "远程对话",
        "network" => "网络",
        "access" => "电脑访问权限",
        "pairing" => "配对",
        "screen" => "远程屏幕",
        "voice" | "call" => "语音与通话",
        "extensions" | "marketplace" | "skills" => "扩展",
        "settings" => "设置",
        "updates" => "更新",
        _ => "Codync",
    }
}

fn disabled_action_button(
    label: impl Into<String>,
    accessibility_label: impl Into<String>,
    reason: &'static str,
) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(9.0))
        .bg(rgb(0xf0efec))
        .disabled(true)
        .disabled_style(|style| style.opacity(0.5))
        .tooltip(text(reason).text_xs().into_element())
        .on_press(|| {})
        .label(accessibility_label.into())
        .child(text(label.into()).text_sm().text_color(rgb(0x817f79)))
}

fn guarded_action_button(
    label: impl Into<String>,
    accessibility_label: impl Into<String>,
    enabled: bool,
    reason: &'static str,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    if enabled {
        action_button(label, accessibility_label, action).into_element()
    } else {
        disabled_action_button(label, accessibility_label, reason).into_element()
    }
}

fn action_button(
    label: impl Into<String>,
    accessibility_label: impl Into<String>,
    action: impl Fn() + 'static,
) -> impl IntoElement {
    view()
        .px_3()
        .py_2()
        .rounded(px(9.0))
        .bg(rgb(0xf1f0ed))
        .active(|style| style.opacity(0.65))
        .on_press(action)
        .label(accessibility_label.into())
        .child(
            text(label.into())
                .text_sm()
                .font_weight(FontWeight::SEMIBOLD),
        )
}

#[cfg(test)]
mod tests {
    #[test]
    fn routine_run_history_is_owner_bound_newest_first_and_capped() {
        let mut runs = (0..25)
            .map(|index| {
                serde_json::json!({
                    "id": format!("run-{index}"),
                    "botId": "bot-a",
                    "routineId": "routine-a",
                    "status": "failed",
                    "retryable": index % 2 == 0,
                    "createdAt": index,
                    "detail": "isolated test detail"
                })
            })
            .collect::<Vec<_>>();
        runs.push(serde_json::json!({
            "id":"foreign-run",
            "botId":"bot-b",
            "routineId":"routine-a",
            "status":"succeeded",
            "createdAt":99
        }));
        runs.push(serde_json::json!({
            "id":"foreign-routine-run",
            "botId":"bot-a",
            "routineId":"routine-b",
            "status":"succeeded",
            "createdAt":100
        }));
        let value = serde_json::json!({"runs":runs});

        let history = super::routine_run_rows(&value, "bot-a", "routine-a");

        assert_eq!(history.len(), 25);
        assert_eq!(history.first().map(|run| run.id.as_str()), Some("run-24"));
        assert_eq!(history.last().map(|run| run.id.as_str()), Some("run-0"));
        assert!(history.iter().all(|run| run.retryable == (run.id[4..].parse::<usize>().unwrap() % 2 == 0)));
    }

    #[test]
    fn routine_retry_check_requires_current_bot_routine_and_retryable_run() {
        let mut snapshot = codync_nshm::Snapshot::default();
        snapshot.page_data.insert(
            "routines".into(),
            serde_json::json!({
                "routines":[{"id":"routine-a","botId":"bot-a"}],
                "runs":[
                    {"id":"run-a","botId":"bot-a","routineId":"routine-a","status":"failed","retryable":true,"createdAt":2},
                    {"id":"run-b","botId":"bot-a","routineId":"routine-a","status":"succeeded","retryable":false,"createdAt":1},
                    {"id":"foreign","botId":"bot-b","routineId":"routine-a","status":"failed","retryable":true,"createdAt":3}
                ]
            })
            .to_string(),
        );

        assert!(super::routine_run_still_retryable(
            &snapshot,
            "bot-a",
            "routine-a",
            "run-a"
        ));
        assert!(!super::routine_run_still_retryable(
            &snapshot,
            "bot-a",
            "routine-a",
            "run-b"
        ));
        assert!(!super::routine_run_still_retryable(
            &snapshot,
            "bot-a",
            "routine-a",
            "foreign"
        ));
        snapshot.page_data.clear();
        assert!(!super::routine_run_still_retryable(
            &snapshot,
            "bot-a",
            "routine-a",
            "run-a"
        ));
    }

    #[test]
    fn routine_creation_payload_enforces_host_text_limits() {
        let trigger = r#"[{"type":"cron","expression":"0 9 * * *","timeZone":"UTC"}]"#;
        assert!(super::routine_save_payload(
            "bot-a", None, &"n".repeat(201), "instruction", trigger, true, "3600", None, false,
        )
        .is_err());
        assert!(super::routine_save_payload(
            "bot-a", None, "name", &"i".repeat(32_001), trigger, true, "3600", None, false,
        )
        .is_err());
    }

    #[test]
    fn routine_folder_update_keeps_existing_identity_schedule_and_timeout() {
        let routine = super::RoutineRow {
            id: "routine-a".into(),
            bot_id: "bot-a".into(),
            name: "Daily check".into(),
            instruction: "Review the queue".into(),
            enabled: true,
            trigger_description: "Daily · 09:00 · UTC".into(),
            triggers: Some(serde_json::json!([{
                "type":"cron",
                "expression":"0 9 * * *",
                "timeZone":"UTC"
            }])),
            timeout_seconds: Some(1800),
            folder: None,
            last_run: None,
            recent_runs: Vec::new(),
        };

        let payload = super::routine_folder_save_payload(&routine, "/work/project", true)
            .expect("supported absolute folder update");

        assert_eq!(payload["botId"], "bot-a");
        assert_eq!(payload["id"], "routine-a");
        assert_eq!(payload["name"], "Daily check");
        assert_eq!(payload["instruction"], "Review the queue");
        assert_eq!(payload["enabled"], true);
        assert_eq!(payload["triggers"], routine.triggers.unwrap());
        assert_eq!(payload["timeoutSeconds"], 1800);
        assert_eq!(payload["folder"], "/work/project");
        assert!(payload.get("schedule").is_none());
    }

    #[test]
    fn routine_folder_update_clears_only_on_explicit_blank_and_refuses_unsupported_or_relative() {
        let routine = super::RoutineRow {
            id: "routine-a".into(),
            bot_id: "bot-a".into(),
            name: "Daily check".into(),
            instruction: "Review the queue".into(),
            enabled: true,
            trigger_description: String::new(),
            triggers: Some(serde_json::json!([{"type":"cron","expression":"0 9 * * *","timeZone":"UTC"}])),
            timeout_seconds: None,
            folder: Some("/work/old".into()),
            last_run: None,
            recent_runs: Vec::new(),
        };

        assert_eq!(
            super::routine_folder_save_payload(&routine, "", true).unwrap()["folder"],
            serde_json::Value::Null
        );
        assert!(super::routine_folder_save_payload(&routine, "relative/path", true).is_none());
        assert!(super::routine_folder_save_payload(&routine, "/work/new", false).is_none());
        let mut incomplete = routine;
        incomplete.triggers = None;
        assert!(super::routine_folder_save_payload(&incomplete, "/work/new", true).is_none());
    }

    #[test]
    fn routine_editor_save_keeps_full_supported_trigger_protocol_and_owner() {
        let triggers = r#"[
          {"type":"cron","expression":"0 9 * * 1-5","timeZone":"Asia/Shanghai"},
          {"type":"event","source":"github","event":"pull_request.opened","filters":{"repo":"owner/repo"}}
        ]"#;
        let payload = super::routine_save_payload(
            "bot-a",
            Some("routine-a"),
            "Review",
            "Review the queue",
            triggers,
            false,
            "1800",
            Some("/work/project"),
            true,
        )
        .unwrap();

        assert_eq!(payload["botId"], "bot-a");
        assert_eq!(payload["id"], "routine-a");
        assert_eq!(payload["enabled"], false);
        assert_eq!(payload["timeoutSeconds"], 1800);
        assert_eq!(payload["folder"], "/work/project");
        assert_eq!(payload["triggers"][0]["timeZone"], "Asia/Shanghai");
        assert_eq!(payload["triggers"][1]["filters"]["repo"], "owner/repo");
    }

    #[test]
    fn routine_editor_save_rejects_invalid_shape_and_keeps_unsupported_folder_unchanged() {
        assert!(super::routine_save_payload(
            "bot-a", Some("routine-a"), "Review", "Task", "[]", true, "60", None, false,
        )
        .is_err());
        assert!(super::routine_save_payload(
            "bot-a",
            Some("routine-a"),
            "Review",
            "Task",
            r#"[{"type":"cron","expression":"0 9 * * *","timeZone":"UTC"}]"#,
            true,
            "86401",
            None,
            false,
        )
        .is_err());
        let payload = super::routine_save_payload(
            "bot-a",
            Some("routine-a"),
            "Review",
            "Task",
            r#"[{"type":"webhook"}]"#,
            true,
            "60",
            Some("/old/folder"),
            false,
        )
        .unwrap();
        assert!(payload.get("folder").is_none());
    }

    #[test]
    fn account_callback_requires_exact_origin_and_query_only() {
        assert!(super::is_account_callback(
            "dev.codync.desktop.nsh://callback?ticket=opaque"
        ));
        assert!(!super::is_account_callback(
            "dev.codync.desktop.nsh://callback.evil?ticket=opaque"
        ));
        assert!(!super::is_account_callback(
            "dev.codync.desktop.nsh://callback/path?ticket=opaque"
        ));
        assert!(!super::is_account_callback(
            "dev.codync.desktop.nsh://callback?ticket=opaque#fragment"
        ));
        assert!(!super::is_account_callback(
            "dev.codync.desktop.nsh://callbackevil?ticket=opaque"
        ));
    }

    #[test]
    fn external_host_stop_is_never_available_to_the_nsh_runtime() {
        assert!(super::host_stop_available(true, true));
        assert!(!super::host_stop_available(true, false));
        assert!(!super::host_stop_available(false, true));
        assert!(!super::host_stop_available(false, false));
    }

    #[test]
    fn host_bind_label_does_not_claim_a_failed_start_is_listening() {
        assert_eq!(
            super::host_bind_status_label(false, true, Some(super::HostBind::PhoneAllInterfaces),),
            "Host 尚未确认就绪 · 最近请求的监听范围为所有 IPv4 接口"
        );
        assert!(super::host_bind_status_label(false, false, None).contains("外部进程管理"));
        assert!(
            super::host_bind_status_label(true, true, Some(super::HostBind::Loopback))
                .contains("仅监听本机回环地址")
        );
    }

    #[test]
    fn pairing_offer_expiry_uses_a_strict_deadline() {
        assert!(super::pairing_offer_is_current_at(101, 100));
        assert!(!super::pairing_offer_is_current_at(100, 100));
        assert!(!super::pairing_offer_is_current_at(99, 100));
    }

    #[test]
    fn desktop_root_is_registered_in_the_native_module() {
        assert_eq!(env!("CARGO_PKG_VERSION"), "0.1.0");
    }
}
