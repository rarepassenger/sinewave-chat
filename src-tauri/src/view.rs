//! Turns engine records into the JSON the UI draws.

use marmot_uniffi as mk;
use serde_json::{Value, json};

use crate::Change;

pub fn change(event: mk::conversions::MarmotEventFfi) -> Option<Change> {
    use mk::conversions::MarmotEventFfi as E;
    let to = |what, account, group| {
        Some(Change {
            what,
            account,
            group,
        })
    };
    match event {
        E::ProjectionUpdated { update } => {
            let group = Some(update.update.group_id_hex);
            to("messages", update.account_id_hex, group)
        }
        E::GroupJoined {
            account_id_hex,
            group_id_hex,
            ..
        }
        | E::GroupStateUpdated {
            account_id_hex,
            group_id_hex,
            ..
        } => to("chats", account_id_hex, Some(group_id_hex)),
        E::DeviceLinkChanged { account_id_hex, .. }
        | E::DeviceLinkActivityChanged { account_id_hex, .. } => to("link", account_id_hex, None),
        E::LinkedDevicesChanged { account_id_hex, .. } => to("devices", account_id_hex, None),
        E::ChatHistoryImportsChanged { account_id_hex, .. } => to("history", account_id_hex, None),
        _ => None,
    }
}

fn emoji(code: Vec<mk::conversions::DeviceLinkEmojiFfi>) -> Value {
    code.into_iter()
        .map(|e| json!({ "emoji": e.emoji, "name": e.description }))
        .collect()
}

fn end_reason(reason: &mk::conversions::DeviceLinkEndReasonFfi) -> &'static str {
    use mk::conversions::DeviceLinkEndReasonFfi as R;
    match reason {
        R::Cancelled => "Linking was cancelled.",
        R::CancelledElsewhere => "Linking was cancelled on your phone.",
        R::CodesDiffer => "The emoji didn't match, so nothing was linked.",
        R::VerificationFailed => "The two devices couldn't verify each other. Nothing was linked.",
        R::TimedOut => "Linking timed out. Nothing was linked.",
        R::AnsweredElsewhere => "Another of your devices is handling this request.",
        R::CannotLink => "Your phone couldn't link this computer. Check its screen for details.",
        R::UpdateOtherDevice => "Update White Noise on your phone, then try again.",
        R::Rejected => "This sign-in was rejected on one of your devices.",
        R::LinkFailed => "Linking didn't finish. Try again.",
    }
}

pub fn link(snapshot: mk::conversions::DeviceLinkSnapshotFfi) -> Value {
    use mk::conversions::{DeviceLinkPromptStateFfi as P, NewDeviceLinkStateFfi as N};
    let state = match snapshot.new_device {
        None => json!({ "state": "idle" }),
        Some(N::WaitingForAnswer) => json!({ "state": "waiting" }),
        Some(N::Comparing { code }) => json!({ "state": "comparing", "code": emoji(code) }),
        Some(N::WaitingForOtherDevice) => json!({ "state": "confirming" }),
        Some(N::Joining) => json!({ "state": "joining" }),
        Some(N::Linked) => json!({ "state": "linked" }),
        Some(N::Ended { reason }) => json!({ "state": "ended", "reason": end_reason(&reason) }),
    };
    let prompts: Vec<Value> = snapshot
        .prompts
        .into_iter()
        .map(|prompt| {
            let state = match prompt.state {
                P::Preparing => json!({ "state": "preparing" }),
                P::Comparing { code } => json!({ "state": "comparing", "code": emoji(code) }),
                P::Linking => json!({ "state": "linking" }),
                P::Linked => json!({ "state": "linked" }),
                P::AddedElsewhere { .. } => json!({ "state": "linked" }),
                P::Ended { reason } => json!({ "state": "ended", "reason": end_reason(&reason) }),
                P::CompetingRequests => {
                    blocked("More than one device is asking to link. Cancel all but one.")
                }
                P::RateLimited { .. } => blocked("Too many link attempts. Try again later."),
                P::TooManyDevices => blocked("This account already has the most devices allowed."),
                P::UpdateThisDevice => blocked("Update Sinewave to link this device."),
                P::CannotLink { .. } | P::UpdateNewDevice => {
                    blocked("The new device needs an update before it can link.")
                }
            };
            json!({ "id": prompt.prompt_id, "link": state })
        })
        .collect();
    let progress = snapshot
        .chat_progress
        .iter()
        .find(|p| p.on_new_device)
        .map(|p| json!({ "total": p.total, "remaining": p.remaining, "closed": p.closed }));
    json!({ "self": state, "prompts": prompts, "progress": progress })
}

fn blocked(reason: &str) -> Value {
    json!({ "state": "blocked", "reason": reason })
}

/// Whether an agent wrote this: an agent item, or words tagged with a turn.
pub fn by_agent(m: &mk::conversions::TimelineMessageRecordFfi) -> bool {
    m.agent_item.is_some() || (m.kind == 9 && tag(&m.tags, "turn").is_some())
}

pub fn chat(row: mk::conversions::ChatListRowFfi, me: &str, agent: bool) -> Value {
    use mk::conversions::{ChatConversationKindFfi as Kind, SelfMembershipFfi as Member};
    let last = row.last_message.map(|m| {
        let text = match (&m.group_system, m.attachment_kind.is_some(), m.deleted) {
            (_, _, true) => "Message deleted".to_owned(),
            (Some(system), _, _) => system.text.clone(),
            (_, true, _) if m.plaintext.trim().is_empty() => "Attachment".to_owned(),
            _ => m.plaintext.clone(),
        };
        json!({
            "text": text,
            "at": m.timeline_at,
            "mine": m.sender == me,
            "sender": m.sender_display_name,
        })
    });
    json!({
        "id": row.group_id_hex,
        "title": row.title,
        "direct": matches!(row.conversation_kind, Kind::Direct),
        "agent": agent,
        "pinned": row.pinned,
        "muted": row.muted,
        "invite": row.pending_confirmation,
        "active": matches!(row.self_membership, Member::Member) && !row.disbanding,
        "unread": row.unread_count,
        "mention": row.unread_mention,
        "last": last,
        "at": row.activity_sort_at,
    })
}

fn tag(tags: &[mk::conversions::MessageTagFfi], name: &str) -> Option<String> {
    tags.iter()
        .find(|t| t.values.first().is_some_and(|v| v == name))
        .and_then(|t| t.values.get(1).cloned())
}

pub fn message(
    m: mk::conversions::TimelineMessageRecordFfi,
    me: &str,
    name: impl Fn(&str) -> String,
) -> Value {
    use mk::conversions::{AgentItemStateFfi as S, MediaAttachmentOutcomeFfi as Media};
    let agent = m.agent_item.map(|item| {
        let state = match item.state {
            S::Running => "running",
            S::Waiting => "waiting",
            S::Done => "done",
            S::Failed => "failed",
            S::Declined => "declined",
            S::Cancelled => "cancelled",
        };
        json!({
            "type": item.item_type,
            "state": state,
            "title": item.title,
            "harness": item.harness,
            "turn": item.turn,
            "fields": serde_json::from_str::<Value>(&item.fields_json).unwrap_or_default(),
        })
    });
    let files: Vec<Value> = m
        .media
        .iter()
        .filter_map(|outcome| match outcome {
            Media::Accepted {
                attachment_index,
                reference,
            } => Some(json!({
                "index": attachment_index,
                "name": reference.display_name,
                "type": reference.media_type,
            })),
            Media::Rejected { .. } => None,
        })
        .collect();
    let reactions: Vec<Value> = m
        .reactions
        .by_emoji
        .into_iter()
        .map(|r| {
            let mine = r.senders.iter().any(|s| s == me);
            json!({ "emoji": r.emoji, "count": r.count, "mine": mine })
        })
        .collect();
    let mine = m.sender == me;
    json!({
        "id": m.message_id_hex,
        "sender": m.sender,
        "name": name(&m.sender),
        "mine": mine,
        "text": m.plaintext,
        "at": m.timeline_at,
        "kind": m.kind,
        "turn": tag(&m.tags, "turn"),
        "system": m.group_system.map(|s| s.text),
        "agent": agent,
        "reply": m.reply_preview.map(|r| json!({
            "id": r.message_id_hex, "name": name(&r.sender), "text": r.plaintext,
        })),
        "reactions": reactions,
        "files": files,
        "edited": m.edit.is_some(),
        "deleted": m.deleted,
        "failed": m.invalidation_status.is_some(),
        // An own message has a source id once a relay has taken it.
        "sent": !mine || m.source_message_id_hex.is_some(),
    })
}

pub fn device(d: mk::conversions::LinkedDeviceFfi) -> Value {
    json!({
        "id": d.slot_id_hex,
        "this": d.is_this_device,
        "name": d.label,
        "client": d.client,
        "platform": d.platform,
        "linked_at": d.linked_at,
        "last_active": d.last_active_at,
        "removing": d.removal_pending,
    })
}
