use anyhow::Result;

use super::{
    Pushed, Repo,
    command::{Exit, run, run_text},
};
use crate::flow::{Flow, OWN_SECTION, config_lines, own_sections};

const FLOW_KEYS: &str = "^(gitflow|sternegit-flow)\\.";

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SetUp {
    pub(crate) develop_made_from: Option<String>,
    pub(crate) pushed_to: Option<String>,
}

impl Repo {
    pub(crate) fn flow(&self) -> Result<Option<Flow>> {
        Ok(Flow::from_config(&self.flow_entries(&[])?))
    }

    fn flow_entries(&self, scope: &[&str]) -> Result<Vec<(String, String)>> {
        let mut args = vec!["config"];
        args.extend(scope);
        args.extend(["--get-regexp", FLOW_KEYS]);
        Ok(config_lines(&run_text(&self.location, &args, Exit::SuccessOrDifference)?))
    }

    pub(crate) fn save_flow(&self, flow: &Flow) -> Result<()> {
        for id in own_sections(&self.flow_entries(&["--local"])?) {
            run(
                &self.location,
                &["config", "--local", "--remove-section", &format!("{OWN_SECTION}.{id}")],
                Exit::Success,
            )?;
        }
        for (key, value) in flow.entries() {
            let adds = key.starts_with(OWN_SECTION);
            let mut args = vec!["config", "--local"];
            if adds {
                args.push("--add");
            }
            args.extend([key.as_str(), value.as_str()]);
            run(&self.location, &args, Exit::Success)?;
        }
        Ok(())
    }

    pub(crate) fn set_up_flow(&self, flow: &Flow) -> Result<SetUp> {
        let develop_made_from = match self.has_branch(&flow.develop) {
            true => None,
            false => {
                run(
                    &self.location,
                    &["branch", "--no-track", &flow.develop, &flow.main],
                    Exit::Success,
                )?;
                Some(flow.main.clone())
            }
        };
        self.save_flow(flow)?;
        let main_is_shared = self.has_upstream(&flow.main)?;
        let pushed_to = match develop_made_from.is_some() && main_is_shared {
            true => match self.push_branch(&flow.develop)? {
                Pushed::Sent(tracking) | Pushed::AlreadyThere(tracking) | Pushed::Forced(tracking) => Some(tracking.upstream),
                Pushed::Behind(_) | Pushed::UpstreamRewritten(_) => None,
            },
            false => None,
        };
        Ok(SetUp {
            develop_made_from,
            pushed_to,
        })
    }
}

#[cfg(test)]
mod tests {
    use anyhow::Result;

    use crate::{
        flow::{Flow, Kind, Place},
        git::scratch::ScratchRepo,
    };

    #[test]
    fn a_repository_without_gitflow_keys_has_no_flow() -> Result<()> {
        let scratch = ScratchRepo::new("flow-none")?;
        scratch.commit("first")?;
        assert_eq!(scratch.open()?.0.flow()?, None);
        Ok(())
    }

    #[test]
    fn setting_up_makes_develop_from_main_and_saves_the_flow() -> Result<()> {
        let scratch = ScratchRepo::new("flow-set-up")?;
        scratch.commit("first")?;
        let main = scratch.git(&["branch", "--show-current"])?.trim().to_owned();
        let flow = Flow::preset(Some(&main));
        let set_up = scratch.open()?.0.set_up_flow(&flow)?;
        assert_eq!(set_up.develop_made_from.as_deref(), Some(main.as_str()));
        assert_eq!(set_up.pushed_to, None);
        assert_eq!(scratch.git(&["rev-parse", "develop"])?, scratch.git(&["rev-parse", &main])?);
        assert_eq!(scratch.git(&["config", "gitflow.prefix.feature"])?.trim(), "feature/");
        assert_eq!(scratch.open()?.0.flow()?, Some(flow));
        Ok(())
    }

    #[test]
    fn saving_again_replaces_the_own_sections_instead_of_adding_to_them() -> Result<()> {
        let scratch = ScratchRepo::new("flow-save-twice")?;
        scratch.commit("first")?;
        let repo = scratch.open()?.0;
        let mut flow = Flow::preset(None);
        let mut support = Kind::custom("support".to_owned(), "Support".to_owned(), "support/".to_owned());
        support.from = Place::Tag;
        flow.kinds.push(support);
        flow.kinds[0].tag = true;
        repo.save_flow(&flow)?;
        repo.save_flow(&flow)?;
        assert_eq!(scratch.open()?.0.flow()?, Some(flow.clone()));
        flow.kinds.pop();
        flow.kinds[0].tag = false;
        repo.save_flow(&flow)?;
        assert_eq!(scratch.open()?.0.flow()?, Some(flow));
        assert_eq!(scratch.git(&["config", "--get-regexp", "^sternegit-flow"]).unwrap_or_default(), "");
        Ok(())
    }
}
