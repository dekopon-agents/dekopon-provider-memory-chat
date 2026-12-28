//! Write authority: the broker enforces read-write JSONL for the record and forget
//! routes and read-only JSONL for recent/search when constructing its routed
//! constraint catalog (`CapabilityRoute::chat_memory_access`, `ConstraintCatalog::new`).
//! The real recent/search implementations call only size/read_chunk; no caller input
//! can make either attempt append/replace. Record is hidden behind delivered-turn
//! curation. Forget is the one command that writes: it runs only under its own
//! `memory-chat.forget` grant, and without it the broker refuses the invocation
//! before the component runs (`published_broker_refuses_forget_without_its_grant`).
//! The injected-storage native denial witness stays in
//! `src/lib.rs::tests::append_survives_refused_replace_and_read_only_denies_write`.
#![cfg(unix)]
use dekopon_broker::{
    Attestation, AttestorGrant, Broker, BrokerLimits, CapabilityRoute, ChatMemoryConfig,
    ChatTransportKind, ConstraintCatalog, ConstraintSet, Conversation, ConversationKind,
    IdentityDirectory, PolicyEngine, PolicyWorld,
};
use dekopon_broker_host::{
    BrokerHostLimits, BrokerProviderRegistry, CommandRunOutcome, Streams, asset::AssetInputs,
};
use dekopon_broker_protocol::{
    ChatScopeClaim, DeliveredAnswer, DeliveredTurnRequest, DeliveryIdentity, InvocationRequest,
};
use dekopon_capability::{
    EffectKind, ExecutionConstraints, InvocationOutcome, StorageAccess, StorageConstraints,
    StorageInterface, StorageScope,
};
use dekopon_core::{Actor, AttestedSubject, RiskLevel};
use dekopon_storage_host::{ContinuityPolicy, StorageHost, StorageLimits};
use serde_json::{Value, json};
use std::{
    io::{self, Read},
    os::unix::fs::DirBuilderExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering},
    thread,
};

const SLACK_USER: &str = "drn:slack:user:t0123abc:u9xyz";
const TRACE: &str = "00-0000000000000000000000000000f1c7-00000000000000f1-00";

type TestResult<T = ()> = Result<T, Box<dyn std::error::Error>>;
type StdoutCapture = thread::JoinHandle<io::Result<Vec<u8>>>;

fn stdout_streams() -> io::Result<(AssetInputs, StdoutCapture)> {
    let (writer, mut reader) = std::os::unix::net::UnixStream::pair()?;
    let captured = thread::Builder::new().spawn(move || {
        let mut bytes = Vec::new();
        reader.read_to_end(&mut bytes)?;
        Ok(bytes)
    })?;
    Ok((
        AssetInputs {
            streams: Some(Streams {
                stdin: None,
                stdout: writer.into(),
            }),
            ..Default::default()
        },
        captured,
    ))
}
fn constraint(
    route: CapabilityRoute,
    effect: EffectKind,
    risk: RiskLevel,
    access: StorageAccess,
) -> TestResult<ConstraintSet> {
    Ok(ConstraintSet {
        route,
        provider: "memory-chat".parse()?,
        effect,
        risk,
        default_secret_use: None,
        egress_profile: None,
        constraints: ExecutionConstraints {
            asset: None,
            timeout_ms: 10_000,
            http: None,
            secret_use: None,
            storage: Some(StorageConstraints {
                interface: StorageInterface::Jsonl,
                access,
                scope: StorageScope::PrivateConversation,
                retention: Default::default(),
                namespace: None,
                isolation: Default::default(),
            }),
        },
    })
}
async fn broker(root: &Path, forget_granted: bool) -> TestResult<Broker> {
    let storage = StorageHost::open(root, StorageLimits::default())?;
    let registry = BrokerProviderRegistry::load_with_storage(
        [PathBuf::from(
            std::env::var_os("DEKOPON_PROVIDER_COMPONENT")
                .ok_or("DEKOPON_PROVIDER_COMPONENT must point to the built component")?,
        )],
        BrokerHostLimits::default(),
        Some(storage),
    )
    .await?;
    let world = PolicyWorld::new(
        ["gateway".parse()?, "maintainer".parse()?],
        registry
            .capabilities()
            .map(|(provider, capability)| (capability.id.clone(), provider.clone())),
    )?;
    let forget = if forget_granted {
        r#"
        @id("forget") permit(principal == Dekopon::Principal::"maintainer",
            action == Dekopon::Action::"memory-chat.forget", resource == Dekopon::Provider::"memory-chat")
            when { context.via == "gateway" && context.agent == "reviewer" };"#
    } else {
        ""
    };
    let base = r#"
        @id("prompt") permit(principal == Dekopon::Principal::"maintainer",
            action == Dekopon::Action::"agent.prompt", resource == Dekopon::Agent::"reviewer")
            when { context.via == "gateway" };
        @id("record") permit(principal == Dekopon::Principal::"maintainer",
            action == Dekopon::Action::"memory-chat.record", resource == Dekopon::Provider::"memory-chat")
            when { context.via == "gateway" && context.agent == "reviewer" };
        @id("recent") permit(principal == Dekopon::Principal::"maintainer",
            action == Dekopon::Action::"memory-chat.recent", resource == Dekopon::Provider::"memory-chat")
            when { context.via == "gateway" && context.agent == "reviewer" };
        @id("search") permit(principal == Dekopon::Principal::"maintainer",
            action == Dekopon::Action::"memory-chat.search", resource == Dekopon::Provider::"memory-chat")
            when { context.via == "gateway" && context.agent == "reviewer" };"#;
    let policy = PolicyEngine::new(&[base, forget].concat(), &world)?;
    let constraints = ConstraintCatalog::new(
        [
            (
                "memory-chat.record",
                CapabilityRoute::ChatMemoryRecord,
                EffectKind::LocalWrite,
                RiskLevel::Medium,
                StorageAccess::ReadWrite,
            ),
            (
                "memory-chat.recent",
                CapabilityRoute::ChatMemoryRecent,
                EffectKind::ReadOnly,
                RiskLevel::High,
                StorageAccess::ReadOnly,
            ),
            (
                "memory-chat.search",
                CapabilityRoute::ChatMemorySearch,
                EffectKind::ReadOnly,
                RiskLevel::High,
                StorageAccess::ReadOnly,
            ),
            (
                "memory-chat.forget",
                CapabilityRoute::ChatMemoryForget,
                EffectKind::LocalWrite,
                RiskLevel::High,
                StorageAccess::ReadWrite,
            ),
        ]
        .into_iter()
        .map(|(name, route, effect, risk, access)| {
            Ok((name.parse()?, constraint(route, effect, risk, access)?))
        })
        .collect::<TestResult<Vec<_>>>()?,
    )?;
    Ok(Broker::new(
        registry,
        "broker".parse()?,
        policy,
        constraints,
        IdentityDirectory::new([(SLACK_USER.parse()?, "maintainer".parse()?)])?,
        BrokerLimits::default(),
    )?
    .with_chat_memory(ChatMemoryConfig {
        continuity_policy: ContinuityPolicy::Paranoid,
        enabled_agents: vec!["reviewer".parse()?],
        max_lookback_turns: 200,
        max_recent_turns: 20,
        max_search_results: 20,
        max_query_bytes: 256,
        max_result_bytes: 65536,
        max_turn_bytes: 32768,
        compaction_target_bytes: 8388608,
        compaction_threshold_bytes: 12582912,
        continuity_migration: None,
    })?)
}
fn peer() -> TestResult<dekopon_broker::AuthenticatedContext> {
    Ok(dekopon_broker::AuthenticatedContext::new(
        "gateway".parse()?,
        Actor::Service {
            principal: "gateway".parse()?,
        },
    )?)
}
fn thread_parts(conversation: &str) -> TestResult<(&str, &str)> {
    conversation
        .split_once(':')
        .ok_or_else(|| format!("expected channel:timestamp, got {conversation:?}").into())
}
fn claim(conversation: &str) -> TestResult<Attestation> {
    let (channel, timestamp) = thread_parts(conversation)?;
    Ok(Attestation::for_chat(
        AttestedSubject::one(SLACK_USER.parse()?)?,
        "reviewer".parse()?,
        ChatScopeClaim {
            transport: "scientist-slack".parse()?,
            kind: ChatTransportKind::Slack,
            conversation: Conversation {
                kind: ConversationKind::Thread,
                container: Some("t0123abc".into()),
                id: channel.into(),
                thread: Some(timestamp.into()),
            },
            trigger: dekopon_broker::Trigger::Message,
            delivery: None,
            participant: None,
            github: None,
            level: None,
        },
    ))
}
fn grant() -> TestResult<AttestorGrant> {
    Ok(AttestorGrant {
        namespaces: Some(vec!["drn:slack:user:t0123abc:*".parse()?]),
    })
}
fn temp_root() -> TestResult<PathBuf> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let root = std::env::temp_dir().join(format!(
        "memory-chat-broker-{}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)?
            .as_nanos()
    ));
    // The storage host rejects group-writable ancestors.
    std::fs::DirBuilder::new().mode(0o700).create(&root)?;
    Ok(root.canonicalize()?)
}
async fn record(broker: &Broker, conversation: &str, id: &str, marker: &str) -> TestResult {
    let timestamp = thread_parts(conversation)?.1;
    record_reply(broker, conversation, timestamp, id, marker).await
}
/// Records a delivered reply posted at `timestamp` in the thread `conversation` names.
async fn record_reply(
    broker: &Broker,
    conversation: &str,
    timestamp: &str,
    id: &str,
    marker: &str,
) -> TestResult {
    let claim = claim(conversation)?;
    let request = DeliveredTurnRequest::new(
        id.parse()?,
        TRACE.parse()?,
        DeliveryIdentity::Slack {
            channel: thread_parts(conversation)?.0.into(),
            timestamp: timestamp.into(),
        },
        marker.to_owned(),
        DeliveredAnswer::accepted_by_transport("assistant".into()),
    );
    let result = broker
        .record_delivered_turn(
            &peer()?,
            Some(&grant()?),
            &claim.bound_to(id.parse()?),
            request,
        )
        .await?;
    assert_eq!(result.outcome, InvocationOutcome::Succeeded, "{result:?}");
    Ok(())
}
async fn invoke_command(
    broker: &Broker,
    conversation: &str,
    argv: &[&str],
    id: &str,
) -> TestResult<(dekopon_broker_protocol::InvocationResult, Vec<u8>)> {
    let claim = claim(conversation)?;
    let peer = peer()?;
    let grant = grant()?;
    let args = argv.iter().map(|s| (*s).to_owned()).collect::<Vec<_>>();
    let proposed = broker
        .run_command(&peer, Some(&grant), Some(&claim), "memory", &args, false)
        .await?;
    let CommandRunOutcome::Proposed {
        capability, input, ..
    } = proposed
    else {
        return Err(format!("expected a proposal for {argv:?}, got {proposed:?}").into());
    };
    let request = InvocationRequest {
        id: id.parse()?,
        capability,
        input,
        trace_parent: TRACE.parse()?,
        secret_use: None,
    };
    let claim = claim.bound_to(request.id.clone());
    let (streams, capture) = stdout_streams()?;
    let result = broker
        .invoke(&peer, Some(&grant), Some(&claim), request, streams)
        .await;
    let bytes = match capture.join() {
        Ok(bytes) => bytes?,
        Err(payload) => std::panic::resume_unwind(payload),
    };
    Ok((result?.result, bytes))
}
async fn read(broker: &Broker, conversation: &str, argv: &[&str], id: &str) -> TestResult<Value> {
    let (result, bytes) = invoke_command(broker, conversation, argv, id).await?;
    assert_eq!(result.outcome, InvocationOutcome::Succeeded, "{result:?}");
    assert_eq!(bytes.iter().filter(|&&b| b == b'\n').count(), 1);
    Ok(serde_json::from_slice(&bytes)?)
}
fn stored_log(root: &Path) -> TestResult<PathBuf> {
    fn visit(dir: &Path, found: &mut Vec<PathBuf>) -> io::Result<()> {
        for entry in std::fs::read_dir(dir)? {
            let path = entry?.path();
            if path.metadata()?.is_dir() {
                visit(&path, found)?;
            } else if std::fs::read(&path)?
                .windows(b"dekopon.chat-memory.turn".len())
                .any(|w| w == b"dekopon.chat-memory.turn")
            {
                found.push(path);
            }
        }
        Ok(())
    }
    let mut found = Vec::new();
    visit(root, &mut found)?;
    let [log] = found
        .try_into()
        .map_err(|logs: Vec<_>| format!("expected one stored log, found {}", logs.len()))?;
    Ok(log)
}
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_records_reads_searches_and_isolates_namespace() -> TestResult {
    let root = temp_root()?;
    let host = broker(&root.join("storage"), false).await?;
    record(
        &host,
        "c0123abc:1712345678.000100",
        "turn-one",
        "Café marker",
    )
    .await?;
    let recent = read(
        &host,
        "c0123abc:1712345678.000100",
        &["recent", "--last", "1"],
        "read-one",
    )
    .await?;
    assert_eq!(recent["turns"][0]["user"], "Café marker");
    let search = read(
        &host,
        "c0123abc:1712345678.000100",
        &["search", "--query", "café"],
        "search-one",
    )
    .await?;
    assert_eq!(search["turns"][0]["user"], "Café marker");
    let isolated = read(
        &host,
        "cother:1712345678.000200",
        &["recent", "--last", "1"],
        "read-other",
    )
    .await?;
    assert_eq!(isolated["turns"], json!([]));
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_bounds_ordered_whole_turns() -> TestResult {
    let root = temp_root()?;
    let host = broker(&root.join("storage"), false).await?;
    for (id, marker) in [
        ("turn-a", "alpha"),
        ("turn-b", "bravo"),
        ("turn-c", "charlie"),
    ] {
        record(
            &host,
            "c0123abc:1712345678.000100",
            id,
            &format!("{marker} {}", "x".repeat(26_000)),
        )
        .await?;
    }
    let result = read(
        &host,
        "c0123abc:1712345678.000100",
        &["recent", "--last", "3"],
        "read-bounded",
    )
    .await?;
    assert_eq!(result["truncated"], true);
    let turns = result["turns"].as_array().unwrap();
    assert!(turns.len() < 3);
    assert_eq!(
        turns.last().unwrap()["user"]
            .as_str()
            .unwrap()
            .split_whitespace()
            .next(),
        Some("charlie")
    );
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_refuses_corrupt_and_truncated_log_lines() -> TestResult {
    for (index, fixture) in [
        b"not-json\n".as_slice(),
        b"{\"format\":\"dekopon.chat-memory.turn\",\"version\":1}".as_slice(),
        b"{\"format\":\"dekopon.chat-memory.turn\",\"version\":2}\n".as_slice(),
        b"{\"format\":\"dekopon.chat-memory.turn\",\"version\":1,\"id\":\"x\",\"commitment\":\"c\",\"user\":\"u\",\"assistant\":\"a\",\"extra\":1}\n".as_slice(),
    ]
    .into_iter()
    .enumerate()
    {
        let root = temp_root()?;
        let host = broker(&root.join("storage"), false).await?;
        record(&host, "c0123abc:1712345678.000100", "seed", "seed").await?;
        std::fs::write(stored_log(&root)?, fixture).unwrap();
        let (result, bytes) = invoke_command(
            &host,
            "c0123abc:1712345678.000100",
            &["recent", "--last", "1"],
            &format!("corrupt-{index}"),
        )
        .await?;
        assert_eq!(result.outcome, InvocationOutcome::Failed, "{result:?}");
        assert!(bytes.is_empty());
        drop(host);
        std::fs::remove_dir_all(root).unwrap();
    }
    Ok(())
}
async fn seed_six_turns(host: &Broker, conversation: &str) -> TestResult {
    for (index, (id, marker)) in [
        ("turn-a", "lunch plans"),
        ("turn-b", "deploy the gateway"),
        ("turn-c", "weather"),
        ("turn-d", "Deploy failed again"),
        ("turn-e", "book club"),
        ("turn-f", "after the deploy, a retro"),
    ]
    .into_iter()
    .enumerate()
    {
        let timestamp = format!("1712345679.00010{index}");
        record_reply(host, conversation, &timestamp, id, marker).await?;
    }
    Ok(())
}
fn ids(result: &Value) -> TestResult<Vec<String>> {
    result["turns"]
        .as_array()
        .ok_or("expected an array of turns")?
        .iter()
        .map(|turn| {
            turn["id"]
                .as_str()
                .map(str::to_owned)
                .ok_or_else(|| "expected a string turn id".into())
        })
        .collect()
}
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_forgets_chosen_turns_under_its_grant() -> TestResult {
    let root = temp_root()?;
    let host = broker(&root.join("storage"), true).await?;
    let conversation = "c0123abc:1712345678.000100";
    seed_six_turns(&host, conversation).await?;
    let found = read(
        &host,
        conversation,
        &["search", "--query", "deploy"],
        "search-deploy",
    )
    .await?;
    let found = ids(&found)?;
    assert_eq!(found.len(), 3);
    let forgotten = read(
        &host,
        conversation,
        &[
            "forget", "--about", "deploy", "--id", &found[0], "--id", &found[1],
        ],
        "forget-deploy",
    )
    .await?;
    assert_eq!(
        forgotten,
        json!({"about":"deploy","removed":[&found[0], &found[1]],"notFound":[],"remaining":4})
    );
    let after = read(
        &host,
        conversation,
        &["search", "--query", "deploy"],
        "search-after",
    )
    .await?;
    assert_eq!(ids(&after)?, [found[2].clone()]);
    let recent = read(
        &host,
        conversation,
        &["recent", "--last", "6"],
        "recent-after",
    )
    .await?;
    let recent = ids(&recent)?;
    assert_eq!(recent.len(), 4);
    assert!(!recent.contains(&found[0]) && !recent.contains(&found[1]));
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
    Ok(())
}
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_refuses_forget_without_its_grant() -> TestResult {
    let root = temp_root()?;
    let host = broker(&root.join("storage"), false).await?;
    let conversation = "c0123abc:1712345678.000100";
    seed_six_turns(&host, conversation).await?;
    let found = ids(&read(
        &host,
        conversation,
        &["search", "--query", "deploy"],
        "search-deploy",
    )
    .await?)?;
    let log = stored_log(&root)?;
    let before = std::fs::read(&log).unwrap();
    let (result, bytes) = invoke_command(
        &host,
        conversation,
        &["forget", "--about", "deploy", "--id", &found[0]],
        "forget-ungranted",
    )
    .await?;
    assert_eq!(result.outcome, InvocationOutcome::Denied, "{result:?}");
    assert!(bytes.is_empty());
    assert_eq!(std::fs::read(&log).unwrap(), before);
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
    Ok(())
}
/// A log just under the compaction threshold: forget must rewrite it within the default
/// guest memory limit, which a copy per stage (bytes, turns, lines, joined) exceeds.
#[tokio::test(flavor = "multi_thread")]
async fn published_broker_forgets_from_a_log_near_the_compaction_threshold() -> TestResult {
    let root = temp_root()?;
    let host = broker(&root.join("storage"), true).await?;
    let conversation = "c0123abc:1712345678.000100";
    record(&host, conversation, "turn-deploy", "deploy the gateway").await?;
    let log = stored_log(&root)?;
    let seeded = std::fs::read(&log).unwrap();
    let template: Value = serde_json::from_slice(&seeded[..seeded.len() - 1]).unwrap();
    let mut filler = Vec::new();
    for index in 0..8_388 {
        let mut turn = template.clone();
        turn["id"] = json!(format!("filler-{index}"));
        turn["user"] = json!("x".repeat(1_060));
        serde_json::to_writer(&mut filler, &turn).unwrap();
        filler.push(b'\n');
    }
    filler.extend_from_slice(&seeded);
    assert!(
        filler.len() > 10_000_000 && filler.len() < 12_582_912,
        "{}",
        filler.len()
    );
    std::fs::write(&log, &filler).unwrap();
    let found = ids(&read(
        &host,
        conversation,
        &["search", "--query", "deploy"],
        "search-large",
    )
    .await?)?;
    assert_eq!(found.len(), 1);
    let forgotten = read(
        &host,
        conversation,
        &["forget", "--about", "deploy", "--id", &found[0]],
        "forget-large",
    )
    .await?;
    assert_eq!(
        forgotten,
        json!({"about":"deploy","removed":[&found[0]],"notFound":[],"remaining":8_388})
    );
    assert_eq!(
        std::fs::read(&log).unwrap(),
        filler[..filler.len() - seeded.len()]
    );
    drop(host);
    std::fs::remove_dir_all(root).unwrap();
    Ok(())
}
