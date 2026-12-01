use super::*;
use crate::Call;

const LIST: &str = r#"{"plugins":[{"name":"demo","path":"/opt/demo/plug"},{"name":"other","path":"/opt/other/plug"}]}"#;

#[test]
fn the_list_round_trips_byte_for_byte_in_order() {
    let l: PluginList = serde_json::from_str(LIST).unwrap();
    assert_eq!(l.plugins[0].name, "demo");
    assert_eq!(serde_json::to_string(&l).unwrap(), LIST);
}

#[test]
fn extra_keys_and_missing_fields_are_refused() {
    for bad in [
        r#"{"plugins":[],"extra":1}"#,
        r#"{}"#,
        r#"{"plugins":[{"name":"demo"}]}"#,
        r#"{"plugins":[{"name":"demo","path":"/p","extra":1}]}"#,
    ] {
        assert!(
            serde_json::from_str::<PluginList>(bad).is_err(),
            "该拒：{bad}"
        );
    }
    assert!(serde_json::from_str::<PluginsAddReq>(r#"{"path":"/p","name":"x"}"#).is_err());
    assert!(serde_json::from_str::<PluginsAddReq>(r#"{}"#).is_err());
    assert!(serde_json::from_str::<PluginsRemoveReq>(r#"{"name":"x","path":"/p"}"#).is_err());
}

#[test]
fn the_two_commands_carry_their_names_and_return_the_whole_list() {
    assert_eq!(PluginsAddReq::NAME, "plugins-add");
    assert_eq!(PluginsRemoveReq::NAME, "plugins-remove");
    fn whole_list<C: Call<Reply = PluginList>>() {}
    whole_list::<PluginsAddReq>();
    whole_list::<PluginsRemoveReq>();
    assert_eq!(
        serde_json::to_string(&PluginsAddReq { path: "/p".into() }).unwrap(),
        r#"{"path":"/p"}"#
    );
}
