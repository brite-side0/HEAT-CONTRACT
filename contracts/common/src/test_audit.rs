#![cfg(test)]

use crate::audit::{AuditEvent, ACTION_BLACKLIST_ADD, ACTION_EMERGENCY, ACTION_PAUSE, TOPIC_AUDIT};
use crate::audit_emitter::{detail, emit_audit_event};
use soroban_sdk::{
    contract, contractimpl, symbol_short,
    testutils::{Address as _, Events, Ledger as _},
    Address, Env, String, Symbol, TryFromVal, Val, Vec,
};

/// Minimal contract used only to provide an on-chain invocation context so that
/// `env.events().publish(..)` inside `emit_audit_event` is captured by the test
/// environment. Library crates have no contract of their own to register.
#[contract]
struct AuditTestContract;

#[contractimpl]
impl AuditTestContract {
    pub fn noop(_env: Env) {}
}

/// Emits an audit event from within a registered contract context and returns
/// the emitting contract's address.
fn emit_within_contract(env: &Env, f: impl FnOnce()) -> Address {
    let id = env.register(AuditTestContract, ());
    env.as_contract(&id, f);
    id
}

/// Reads the single audit event recorded by the environment and decodes it into
/// its topics tuple and typed `AuditEvent` payload.
fn read_single_event(env: &Env) -> (Address, Vec<Val>, AuditEvent) {
    let events = env.events().all();
    assert_eq!(events.len(), 1, "expected exactly one emitted event");
    let (contract, topics, data): (Address, Vec<Val>, Val) = events.get(0).unwrap();
    let event = AuditEvent::try_from_val(env, &data).expect("event data must decode to AuditEvent");
    (contract, topics, event)
}

#[test]
fn detail_builds_symbol_string_pair() {
    let env = Env::default();
    let (key, value) = detail(&env, symbol_short!("reason"), "breach");
    assert_eq!(key, symbol_short!("reason"));
    assert_eq!(value, String::from_str(&env, "breach"));
}

#[test]
fn pause_event_has_correct_topics_and_payload() {
    let env = Env::default();
    let admin = Address::generate(&env);
    let contract_name = symbol_short!("common");

    let id = emit_within_contract(&env, || {
        emit_audit_event(
            &env,
            &admin,
            ACTION_PAUSE,
            contract_name.clone(),
            Vec::new(&env),
        );
    });

    let (emitter, topics, event) = read_single_event(&env);

    // Topics are published as (TOPIC_AUDIT, action_type, admin_address).
    assert_eq!(emitter, id);
    assert_eq!(topics.len(), 3);
    assert_eq!(
        Symbol::try_from_val(&env, &topics.get(0).unwrap()).unwrap(),
        TOPIC_AUDIT
    );
    assert_eq!(
        Symbol::try_from_val(&env, &topics.get(1).unwrap()).unwrap(),
        ACTION_PAUSE
    );
    assert_eq!(
        Address::try_from_val(&env, &topics.get(2).unwrap()).unwrap(),
        admin
    );

    assert_eq!(event.admin_address, admin);
    assert_eq!(event.action_type, ACTION_PAUSE);
    assert_eq!(event.contract, contract_name);
    assert_eq!(event.details.len(), 0);
}

#[test]
fn blacklist_event_carries_supplied_details() {
    let env = Env::default();
    let admin = Address::generate(&env);

    let mut details = Vec::new(&env);
    details.push_back(detail(&env, symbol_short!("target"), "target-addr"));
    details.push_back(detail(&env, symbol_short!("by"), "admin-addr"));

    emit_within_contract(&env, || {
        emit_audit_event(
            &env,
            &admin,
            ACTION_BLACKLIST_ADD,
            symbol_short!("common"),
            details,
        );
    });

    let (_, _, event) = read_single_event(&env);
    assert_eq!(event.action_type, ACTION_BLACKLIST_ADD);
    assert_eq!(event.details.len(), 2);
    assert_eq!(event.details.get(0).unwrap().0, symbol_short!("target"));
}

#[test]
fn emergency_event_timestamp_matches_ledger() {
    let env = Env::default();
    env.ledger().set_timestamp(1_700_000_000);
    let admin = Address::generate(&env);

    emit_within_contract(&env, || {
        emit_audit_event(
            &env,
            &admin,
            ACTION_EMERGENCY,
            symbol_short!("common"),
            Vec::new(&env),
        );
    });

    let (_, _, event) = read_single_event(&env);
    assert_eq!(event.action_type, ACTION_EMERGENCY);
    assert_eq!(event.timestamp, env.ledger().timestamp());
    assert_eq!(event.timestamp, 1_700_000_000);
}
