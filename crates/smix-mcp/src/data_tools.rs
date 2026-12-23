use crate::act_tools::failure;
use crate::*;
use smix_driver::Platform;
use smix_mcp::read_back::ReadBack;

#[tool_router(router = data_router, vis = "pub(crate)")]
impl SmixMcpService {
    #[tool(
        description = "Empty an app's data, so that it starts as if just installed, and start the app again. On Android this also takes back the runtime permissions the app was granted. On a phone it is for the phone's owner to decide: ask them first, and once they have agreed a person runs `smix sim allow-destructive --device <device>` at the command line, never you on your own. Without that it is refused and nothing is sent to the phone. Refused too while another session holds the device; this session then holds it until smix_release, also when SMIX_UDID bound it. Answers verified: true when the app's folders on an iOS simulator were read before the app started again and nothing was in them, and fails when something was still there, with the error's data naming the paths; verified: false with the reason on Android, where an app's data cannot be read from outside. Needs smix_use; on iOS also smix_launch_app for the same app."
    )]
    /// CLI: smix sim clear-data
    async fn smix_clear_app_data(
        &self,
        Parameters(params): Parameters<BundleParams>,
    ) -> Result<CallToolResult, McpError> {
        const VERB: &str = "smix_clear_app_data";
        let bundle = params.bundle_id.as_str();
        let mut app = self.bound_app_mut().await?;
        let udid = app.udid().ok_or_else(missing_udid_error)?.to_string();
        let platform = app.driver().platform();
        let other_session = match platform {
            Platform::Ios => smix_mcp::needs_the_session_of(bundle, app.session_app()),
            Platform::Android => None,
        };
        if let Some(why) = other_session {
            return Err(McpError::invalid_params(why, None));
        }
        smix_mcp::in_nobody_s_scope(&udid).map_err(|why| McpError::invalid_params(why, None))?;
        // an Android device was taken on the way to the App
        if !smix_mcp::device_hold::holds(&app, &udid) {
            smix_mcp::device_hold::hold(&mut app, &udid)
                .map_err(|why| McpError::internal_error(why.to_string(), None))?;
        }
        let cleared = app
            .clear_app_data_reading(bundle)
            .await
            .map_err(|e| failure(VERB, &e))?;
        match platform {
            Platform::Ios => {}
            Platform::Android => app
                .attach_in_place(bundle, false)
                .await
                .map_err(|e| failure(VERB, &e))?,
        }
        let read = ReadBack::of_cleared(&cleared).looked(Some(cleared.took));
        // "cleared" is said only of data that was read and found gone
        let did = if read.is_verified() {
            format!("cleared the data of {bundle}, then started it again")
        } else {
            format!("asked the device to clear the data of {bundle}, then started it again")
        };
        let said = std::iter::once(did)
            .chain(cleared.warnings)
            .collect::<Vec<_>>()
            .join("\n");
        tap_report::acted(VERB, said, &read)
    }
}
