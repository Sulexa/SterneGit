use std::collections::BTreeSet;

use serde_json::{Map, Value};

use super::manifest::Manifest;

const ENDPOINTS: &str = "endpoints";
const IMAGES: &str = "images";
const REMOTE_HOSTS: &str = "remote_hosts";
const SIGN_IN: &str = "sign_in";
const FEATURES: &str = "features";
const TOKEN_ENDPOINTS: &str = "token_endpoints";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Grant {
    pub(crate) endpoints: BTreeSet<String>,
    pub(crate) images: BTreeSet<String>,
    pub(crate) remote_hosts: BTreeSet<String>,
    pub(crate) sign_in: BTreeSet<String>,
    pub(crate) features: BTreeSet<String>,
    pub(crate) token_endpoints: BTreeSet<String>,
}

impl Grant {
    pub(crate) fn asked_by(manifest: &Manifest) -> Self {
        let mut asked = Self::default();
        for service in &manifest.services {
            asked
                .endpoints
                .extend(service.endpoints.iter().map(|(_, template)| template.clone()));
            asked.token_endpoints.extend(
                service
                    .endpoints
                    .iter()
                    .filter(|(name, _)| service.token_endpoints.contains(name))
                    .map(|(_, template)| template.clone()),
            );
            asked.images.extend(service.images.iter().cloned());
            asked
                .remote_hosts
                .extend(service.remotes.iter().flat_map(|remote| remote.hosts.iter().cloned()));
            asked.sign_in.extend(
                service
                    .sign_in
                    .iter()
                    .flat_map(|sign_in| sign_in.urls.iter().map(|(_, template)| template.clone())),
            );
        }
        asked.features.extend(manifest.features.iter().cloned());
        asked
    }

    pub(crate) fn beyond(&self, granted: &Grant) -> Option<Grant> {
        let more = |asked: &BTreeSet<String>, granted: &BTreeSet<String>| {
            asked.difference(granted).cloned().collect()
        };
        let token_endpoints: BTreeSet<String> = more(&self.token_endpoints, &granted.token_endpoints);
        let mut endpoints: BTreeSet<String> = more(&self.endpoints, &granted.endpoints);
        endpoints.extend(token_endpoints.iter().cloned());
        let additions = Grant {
            endpoints,
            token_endpoints,
            images: more(&self.images, &granted.images),
            remote_hosts: more(&self.remote_hosts, &granted.remote_hosts),
            sign_in: more(&self.sign_in, &granted.sign_in),
            features: more(&self.features, &granted.features),
        };
        (!additions.is_empty()).then_some(additions)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.lists().iter().all(|(_, list)| list.is_empty())
    }

    pub(crate) fn from_json(value: &Value) -> Self {
        let list = |name: &str| -> BTreeSet<String> {
            value
                .get(name)
                .and_then(Value::as_array)
                .map(|items| items.iter().filter_map(Value::as_str).map(str::to_owned).collect())
                .unwrap_or_default()
        };
        Self {
            endpoints: list(ENDPOINTS),
            images: list(IMAGES),
            remote_hosts: list(REMOTE_HOSTS),
            sign_in: list(SIGN_IN),
            features: list(FEATURES),
            token_endpoints: list(TOKEN_ENDPOINTS),
        }
    }

    pub(crate) fn to_json(&self) -> Value {
        let fields: Map<String, Value> = self
            .lists()
            .into_iter()
            .map(|(name, list)| (name.to_owned(), list.iter().cloned().collect()))
            .collect();
        Value::Object(fields)
    }

    fn lists(&self) -> [(&'static str, &BTreeSet<String>); 6] {
        [
            (ENDPOINTS, &self.endpoints),
            (IMAGES, &self.images),
            (REMOTE_HOSTS, &self.remote_hosts),
            (SIGN_IN, &self.sign_in),
            (FEATURES, &self.features),
            (TOKEN_ENDPOINTS, &self.token_endpoints),
        ]
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::Grant;
    use crate::connect::manifest::{Manifest, samples};

    fn github() -> Grant {
        let manifest = Manifest::parse(samples::github().to_string().as_bytes()).unwrap();
        Grant::asked_by(&manifest)
    }

    fn set(items: &[&str]) -> std::collections::BTreeSet<String> {
        items.iter().map(|item| (*item).to_owned()).collect()
    }

    #[test]
    fn a_connector_asks_for_every_origin_host_and_sign_in_address_its_services_name() {
        let mut manifest = samples::minimal("fake");
        manifest["features"] = json!(["pulls"]);
        let hosted = &mut manifest["services"][0];
        hosted["endpoints"]["web"] = json!("https://example.com/");
        hosted["images"] = json!(["https://images.example.com/"]);
        hosted["sign_in"][0]["create_url"] = json!("{web}settings/tokens");
        let mut on_premises = manifest["services"][0].clone();
        on_premises["id"] = json!("server");
        on_premises["fields"] = json!([{ "id": "server", "label": "Server", "kind": "url" }]);
        on_premises["endpoints"] = json!({ "api": "{server}/api/" });
        on_premises["images"] = json!([]);
        on_premises["remotes"][0]["hosts"] = json!(["{server.host}"]);
        on_premises["sign_in"] = json!([{ "method": "pasted_token", "token": { "kind": "bearer" } }]);
        manifest["services"].as_array_mut().unwrap().push(on_premises);
        let asked = Grant::asked_by(&Manifest::parse(manifest.to_string().as_bytes()).unwrap());
        assert_eq!(
            asked,
            Grant {
                endpoints: set(&["https://api.example.com/v1/", "https://example.com/", "{server}/api/"]),
                images: set(&["https://images.example.com/"]),
                remote_hosts: set(&["example.com", "{server.host}"]),
                sign_in: set(&["{web}settings/tokens"]),
                features: set(&["pulls"]),
                token_endpoints: set(&["https://api.example.com/v1/", "{server}/api/"]),
            }
        );
    }

    #[test]
    fn an_endpoint_that_starts_carrying_the_token_is_asked_again() {
        let mut manifest = samples::minimal("fake");
        manifest["services"][0]["endpoints"]["web"] = json!("https://example.com/");
        let granted = Grant::asked_by(&Manifest::parse(manifest.to_string().as_bytes()).unwrap());
        manifest["services"][0]["token_endpoints"] = json!(["api", "web"]);
        let update = Grant::asked_by(&Manifest::parse(manifest.to_string().as_bytes()).unwrap());
        assert_eq!(
            update.beyond(&granted),
            Some(Grant {
                endpoints: set(&["https://example.com/"]),
                token_endpoints: set(&["https://example.com/"]),
                ..Grant::default()
            })
        );
        assert_eq!(granted.beyond(&update), None);
    }

    #[test]
    fn only_what_the_grant_lacks_is_asked_again() {
        let granted = github();
        assert_eq!(granted.beyond(&granted), None);
        let mut update = granted.clone();
        update.features.insert("pulls.review".into());
        update.remote_hosts.insert("gist.github.com".into());
        update.endpoints.remove("https://github.com/");
        assert_eq!(
            update.beyond(&granted),
            Some(Grant {
                remote_hosts: set(&["gist.github.com"]),
                features: set(&["pulls.review"]),
                ..Grant::default()
            })
        );
    }

    #[test]
    fn a_grant_reads_back_what_it_wrote_and_ignores_strays() {
        let granted = github();
        assert_eq!(Grant::from_json(&granted.to_json()), granted);
        let stray = json!({ "features": ["pulls", 7], "unknown": ["x"] });
        assert_eq!(Grant::from_json(&stray), Grant { features: set(&["pulls"]), ..Grant::default() });
    }
}
