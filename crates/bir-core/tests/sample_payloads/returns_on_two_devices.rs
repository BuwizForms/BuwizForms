//! Every form's samples between two devices, with the stand-in server.

use std::sync::Arc;

use bir_core::mock_account::{MockAccount, MockOptions, TinState};
use bir_submit::{SubmitConfig, Submitter};
use serde_json::Value;

use super::returns_between_devices::{every_form_goes_over, one_of_every_form};

const EMAIL: &str = "juana@example.com";

struct SignedIn(String);

impl bir_submit::TokenSource for SignedIn {
    fn access_token(
        &self,
        _force_refresh: bool,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = Result<String, bir_submit::ClientError>> + Send + '_>,
    > {
        let token = self.0.clone();
        Box::pin(async move { Ok(token) })
    }

    fn login(&self) -> Option<String> {
        Some(EMAIL.into())
    }

    fn session_ended(&self) {}
}

fn account(url: &str, token: &str) -> Submitter {
    Submitter::new(
        SubmitConfig::new(url).unwrap(),
        Box::new(bir_submit::secrets::MemoryStore::default()),
        Arc::new(SignedIn(token.to_owned())),
    )
}

async fn go(samples: &[(String, Vec<Value>)]) {
    let options = MockOptions {
        returns_online: true,
        account_origin: Some(bir_submit::tins::account_site()),
        ..MockOptions::default()
    };
    let server = MockAccount::start_with("127.0.0.1:0".parse().unwrap(), options)
        .await
        .unwrap();
    server.add_tin(EMAIL, "123-456-788-00000", TinState::Approved);
    let accounts = [(); 2].map(|()| account(&server.url(), &server.app_token(EMAIL)));
    every_form_goes_over(accounts, samples).await;
}

/// `UPDATE_SAMPLE_PAYLOADS=1` writes the kept samples again.
#[test]
fn every_form_is_the_same_on_the_other_device() {
    let samples = super::agent_seeds().into_iter();
    let samples: Vec<_> = samples
        .map(|(form, samples)| (form.to_owned(), samples))
        .collect();
    if std::env::var_os("UPDATE_SAMPLE_PAYLOADS").is_some() {
        let largest = |samples: &[Value]| {
            let size = |sample: &&Value| sample.to_string().len();
            samples.iter().max_by_key(size).unwrap().clone()
        };
        let one = samples
            .iter()
            .map(|(form, samples)| (form, [largest(samples)]));
        let mut lines: Vec<String> = Vec::new();
        for sample in one {
            lines.push(serde_json::to_string(&sample).unwrap());
        }
        let file = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/sample_payloads/fixtures/one-of-every-form.json"
        );
        std::fs::write(file, format!("[\n{}\n]\n", lines.join(",\n"))).unwrap();
        return;
    }
    // The largest forms need more than a test thread has.
    let run = std::thread::Builder::new()
        .stack_size(64 << 20)
        .spawn(move || {
            let mut runtime = tokio::runtime::Builder::new_current_thread();
            let runtime = runtime.enable_all().build().unwrap();
            runtime.block_on(go(&samples));
            runtime.block_on(go(&one_of_every_form()));
        });
    run.unwrap().join().unwrap();
}
