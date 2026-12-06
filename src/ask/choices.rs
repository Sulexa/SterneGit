use serde_json::Value;

use crate::settings::{Fields, settings_file};

const PROGRAM_FIELD: &str = "agent_program";
const MODEL_FIELD: &str = "agent_model";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Model {
    #[default]
    Sonnet,
    Opus,
    Haiku,
    Fable,
}

impl Model {
    pub(crate) const ALL: [Model; 4] = [Model::Sonnet, Model::Opus, Model::Haiku, Model::Fable];

    pub(crate) fn alias(self) -> &'static str {
        match self {
            Model::Sonnet => "sonnet",
            Model::Opus => "opus",
            Model::Haiku => "haiku",
            Model::Fable => "fable",
        }
    }

    fn named(alias: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|model| model.alias() == alias)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct AgentChoices {
    pub(crate) program: Option<String>,
    pub(crate) model: Model,
}

impl AgentChoices {
    fn read(fields: &Fields) -> Self {
        Self {
            program: fields
                .get(PROGRAM_FIELD)
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|program| !program.is_empty())
                .map(str::to_owned),
            model: fields.get(MODEL_FIELD).and_then(Value::as_str).and_then(Model::named).unwrap_or_default(),
        }
    }

    fn write(&self, fields: &mut Fields) {
        match &self.program {
            Some(program) => fields.insert(PROGRAM_FIELD.into(), program.clone().into()),
            None => fields.remove(PROGRAM_FIELD),
        };
        fields.insert(MODEL_FIELD.into(), self.model.alias().into());
    }

    pub(crate) fn saved() -> Self {
        settings_file().map_or_else(Self::default, |file| Self::read(&file.read()))
    }

    pub(crate) fn save(&self) {
        if let Some(file) = settings_file() {
            let _ = file.update(|fields| self.write(fields));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{AgentChoices, Model};
    use crate::settings::Fields;

    #[test]
    fn the_choices_read_back_and_an_emptied_program_is_forgotten() {
        let mut fields = Fields::new();
        let chosen = AgentChoices {
            program: Some("C:\\tools\\claude.exe".to_owned()),
            model: Model::Opus,
        };
        chosen.write(&mut fields);
        assert_eq!(AgentChoices::read(&fields), chosen);
        AgentChoices::default().write(&mut fields);
        assert_eq!(AgentChoices::read(&fields), AgentChoices::default());
        assert_eq!(AgentChoices::default().model, Model::Sonnet);
    }

    #[test]
    fn an_unknown_model_falls_back_to_the_default() {
        let mut fields = Fields::new();
        fields.insert("agent_model".into(), "gpt".into());
        fields.insert("agent_program".into(), "  ".into());
        assert_eq!(AgentChoices::read(&fields), AgentChoices::default());
    }
}
