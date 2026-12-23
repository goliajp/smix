mod a_failed_bring_up_drops_its_own_row;
mod a_health_answer_is_read_whole;
mod a_port_recorded_for_another_device;
mod a_refused_port_is_not_a_silent_one;
mod a_settled_device_is_closed_by_its_own_rows;
mod an_unusable_session_is_refused;
mod android_up_asks_the_automation_after_health;
mod android_up_asks_what_the_runner_sees;
mod attach_seam;
mod ios_runner_down_asks_who_holds_it;
mod lifecycle;
mod no_runner_target_overrides_automatic_signing;
mod one_runner_per_android_device;
mod progress_goes_where_the_caller_chose;
mod session_split;
#[cfg(unix)]
#[path = "../standins/mod.rs"]
mod standins;
mod the_runner_answering_is_ours;
mod the_runner_bundle_ids_follow_one_setting;
mod timeout_falls_back_to_attach;
mod up_asks_the_session;
