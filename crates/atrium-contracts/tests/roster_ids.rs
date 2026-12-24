//! PostgreSQL bootstraps the roster with `gen_random_uuid()`; user-created
//! roles and agents use `UUIDv7`. Both have to round trip through typed clients.

use atrium_contracts::ids::{AgentInstanceId, ProjectId, RoleId, RunId, TaskId};
use atrium_contracts::mcp::AgentGetInput;
use serde_json::json;

#[test]
fn bootstrap_and_user_roster_ids_round_trip_without_relaxing_other_wire_ids() {
    let bootstrap = "2ace105a-90c7-41e9-86be-d3234efe3c1a";
    let created = "0195b49e-699f-7e8d-a60c-d76124c6e8aa";
    for raw in [bootstrap, created] {
        let request = json!({"project_id":created, "agent_id":raw});
        let parsed: AgentGetInput = serde_json::from_value(request.clone()).unwrap();
        assert_eq!(serde_json::to_value(parsed).unwrap(), request);
        assert_eq!(raw.parse::<RoleId>().unwrap().to_string(), raw);
    }
    for invalid in [
        bootstrap.to_uppercase(),
        bootstrap.replace('-', ""),
        bootstrap.replace("-41e9-", "-11e9-"),
        bootstrap.replace("-86be-", "-76be-"),
        "00000000-0000-0000-0000-000000000000".to_owned(),
    ] {
        assert!(invalid.parse::<AgentInstanceId>().is_err(), "{invalid}");
        assert!(invalid.parse::<RoleId>().is_err(), "{invalid}");
    }
    assert!(bootstrap.parse::<ProjectId>().is_err());
    assert!(bootstrap.parse::<TaskId>().is_err());
    assert!(bootstrap.parse::<RunId>().is_err());
    for schema in [
        schemars::schema_for!(RoleId),
        schemars::schema_for!(AgentInstanceId),
    ] {
        assert!(
            schema.as_value()["pattern"]
                .as_str()
                .unwrap()
                .contains("[47]")
        );
    }
}
