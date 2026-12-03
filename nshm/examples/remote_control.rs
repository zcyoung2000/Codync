//! Operator tool for explicit local Host remote-access actions; never starts a Host.
//! Keep pairing links on your screen: they are temporary pairing capabilities.
use anyhow::{Result, bail, ensure};
use codync_nshm::remote::{
    host::{LocalHost, PairingDecision},
    protocol,
    secrets::Secret,
};
use serde_json::json;

fn help() {
    println!(
        "Codync NSH local remote-access control\n\
    cargo run -p codync-nshm --example remote_control -- status\n\
    ... -- pairing                  Display a new one-time phone pairing link\n\
    ... -- requests                 Display pending phones and comparison codes\n\
    ... -- decide <id> <code> deny|phone|join\n\
    ... -- devices                  Display paired devices\n\
    ... -- revoke <device-public-key>\n\
    ... -- cloud on|off\n\
    ... -- relay <https-base-url>    Read registration token from piped stdin\n\nUses CODYNC_URL / CODYNC_PORT and CODYNC_TOKEN_FILE / CODYNC_HOME.\n\
Do not put tokens in arguments or share pairing links in logs."
    );
}
fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let Some(command) = args.first().map(String::as_str) else {
        help();
        return Ok(());
    };
    if matches!(command, "--help" | "help" | "-h") {
        help();
        return Ok(());
    }
    // Called only after an explicit command, so --help never opens a credential file.
    let host = LocalHost::from_env()?;
    match command {
        "status" => {
            let status = host.cloud_status()?;
            println!(
                "{}",
                serde_json::to_string_pretty(
                    &json!({"enabled":status.enabled,"connected":status.connected,"registered":status.registered,"url":status.url,"relay":status.relay,"owner":status.owner.map(|o| json!({"userId":o.user_id,"email":o.email})),"approval":status.approval,"canJoinAccount":status.can_join_account})
                )?
            );
        }
        "pairing" => {
            let offer = host.pairing(false)?;
            println!(
                "{}\nExpires at: {} ms since Unix epoch",
                offer.pairing_url, offer.expires_at
            );
            println!(
                "After opening it on the phone, run requests and compare both six-digit codes before deciding."
            );
        }
        "requests" => {
            for request in host.pairing_requests()? {
                println!(
                    "{}",
                    serde_json::to_string_pretty(
                        &json!({"id":request.request_id,"device":request.device_name,"platform":request.platform,"email":request.email,"code":request.code,"canJoin":request.can_join,"phoneOnly":request.phone_only,"removes":request.removes,"expiresAt":request.expires_at})
                    )?
                );
            }
        }
        "decide" => {
            ensure!(
                args.len() == 4,
                "decide requires request-id, comparison-code and deny|phone|join"
            );
            let request = host
                .pairing_requests()?
                .into_iter()
                .find(|r| r.request_id == args[1])
                .ok_or_else(|| anyhow::anyhow!("request no longer exists"))?;
            ensure!(
                protocol::ct_eq(request.code.as_bytes(), args[2].as_bytes()),
                "comparison code does not match"
            );
            let decision = match args[3].as_str() {
                "deny" => PairingDecision::Decline,
                "phone" => {
                    ensure!(
                        request.phone_only,
                        "this request cannot use phone-only access"
                    );
                    PairingDecision::PhoneOnly
                }
                "join" => {
                    ensure!(request.can_join, "this request cannot join an account");
                    PairingDecision::JoinAccount
                }
                _ => bail!("decision is deny, phone or join"),
            };
            host.decide_pairing(&request.request_id, decision)?;
            println!("Decision sent to the official Host.");
        }
        "devices" => println!("{}", serde_json::to_string_pretty(&host.devices()?)?),
        "revoke" => {
            ensure!(args.len() == 2, "revoke requires a device public key");
            host.revoke_device(&args[1])?;
            println!("Device revoked.");
        }
        "cloud" => {
            ensure!(
                args.len() == 2 && matches!(args[1].as_str(), "on" | "off"),
                "cloud requires on|off"
            );
            host.set_cloud_enabled(args[1] == "on")?;
            println!("Cloud setting sent to the official Host.");
        }
        "relay" => {
            use std::io::{BufRead as _, IsTerminal as _};
            ensure!(args.len() == 2, "relay requires an HTTPS base URL");
            ensure!(
                !std::io::stdin().is_terminal(),
                "pipe the relay token from a secure store; do not type an echoed token"
            );
            let mut token = zeroize::Zeroizing::new(String::new());
            std::io::stdin().lock().read_line(&mut token)?;
            let token = Secret::new(token.trim().to_owned());
            host.set_relay(&args[1], Some(&token))?;
            println!("Relay setting sent to the official Host.");
        }
        _ => {
            help();
            bail!("unknown command");
        }
    }
    Ok(())
}
