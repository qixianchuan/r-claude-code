use reqwest::Url;
use std::{env, net::IpAddr, time::Duration};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Protocol {
    OpenAi,
    Anthropic,
}
impl Protocol {
    pub fn name(self) -> &'static str {
        match self {
            Self::OpenAi => "openai",
            Self::Anthropic => "anthropic",
        }
    }
    fn prefix(self) -> &'static str {
        match self {
            Self::OpenAi => "OPENAI",
            Self::Anthropic => "ANTHROPIC",
        }
    }
    fn base(self) -> &'static str {
        match self {
            Self::OpenAi => "https://api.openai.com/v1",
            Self::Anthropic => "https://api.anthropic.com/v1",
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
pub struct Selection {
    pub protocol: Protocol,
    pub model: String,
}
impl Selection {
    pub fn default_env() -> Result<Self, &'static str> {
        match env::var("RCC_PROVIDER") {
            Ok(p) => Self::parse(&p),
            Err(env::VarError::NotPresent) => Self::parse("openai"),
            _ => Err("Invalid RCC_PROVIDER"),
        }
    }
    pub fn parse(value: &str) -> Result<Self, &'static str> {
        let (alias, model) = value
            .split_once(':')
            .map_or((value, None), |(a, m)| (a, Some(m)));
        let protocol = match alias {
            "openai" => Protocol::OpenAi,
            "anthropic" => Protocol::Anthropic,
            _ => return Err("Expected openai[:model] or anthropic[:model]"),
        };
        let model = match model {
            Some(m) if valid_model(m) => m.into(),
            Some(_) => return Err("Invalid model ID"),
            None => env::var(format!("{}_MODEL", protocol.prefix())).unwrap_or_default(),
        };
        Ok(Self { protocol, model })
    }
    pub fn label(&self) -> String {
        let model = if valid_model(&self.model) {
            &self.model
        } else {
            "unconfigured"
        };
        format!("{}:{model}", self.protocol.name())
    }
}
fn valid_model(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(|c| c.is_control() || c.is_whitespace())
}

pub fn list() {
    for protocol in [Protocol::OpenAi, Protocol::Anthropic] {
        let s = Selection::parse(protocol.name()).expect("registered protocol");
        println!(
            "{}  {}",
            s.label(),
            if Config::load(&s).is_ok() {
                "configured"
            } else {
                "not configured"
            }
        );
    }
}

pub struct Config {
    pub diagnostics: crate::events::Level,
    pub protocol: Protocol,
    pub window: usize,
    pub endpoint: Url,
    pub model: String,
    pub key: String,
    pub include_usage: bool,
    pub timeout: Duration,
}
fn endpoint(base: &str, protocol: Protocol) -> Option<Url> {
    if base.trim() != base || base.chars().any(char::is_control) {
        return None;
    }
    let mut url = Url::parse(base).ok()?;
    let local = url
        .host_str()?
        .trim_matches(['[', ']'])
        .parse::<IpAddr>()
        .is_ok_and(|ip| ip.is_loopback());
    if !(url.scheme() == "https" || url.scheme() == "http" && local)
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return None;
    }
    let path = url.path().trim_end_matches('/');
    let suffix = match protocol {
        Protocol::OpenAi => "/chat/completions",
        Protocol::Anthropic if path.ends_with("/v1") => "/messages",
        Protocol::Anthropic => "/v1/messages",
    };
    url.set_path(&format!("{path}{suffix}"));
    Some(url)
}

impl Config {
    pub fn service_url(selected: &Selection) -> Result<Url, &'static str> {
        let protocol = selected.protocol;
        let error = match protocol {
            Protocol::OpenAi => "Invalid OPENAI_BASE_URL",
            Protocol::Anthropic => "Invalid ANTHROPIC_BASE_URL",
        };
        let base = match env::var(format!("{}_BASE_URL", protocol.prefix())) {
            Ok(s) => s,
            Err(env::VarError::NotPresent) => protocol.base().to_owned(),
            _ => return Err(error),
        };
        endpoint(&base, protocol).ok_or(error)
    }
    pub fn load(selected: &Selection) -> Result<Self, &'static str> {
        let diagnostics = crate::events::Level::load()?;
        let protocol = selected.protocol;
        let (key_error, model_error) = match protocol {
            Protocol::OpenAi => (
                "Missing or invalid OPENAI_API_KEY",
                "Missing or invalid OPENAI_MODEL",
            ),
            Protocol::Anthropic => (
                "Missing or invalid ANTHROPIC_API_KEY",
                "Missing or invalid ANTHROPIC_MODEL",
            ),
        };
        let endpoint = Self::service_url(selected)?;
        let key = env::var(format!("{}_API_KEY", protocol.prefix()))
            .ok()
            .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or(key_error)?;
        if !valid_model(&selected.model) {
            return Err(model_error);
        }
        let include_usage = match (protocol, env::var("RCC_INCLUDE_USAGE").as_deref()) {
            (Protocol::Anthropic, _) | (_, Ok("1") | Err(env::VarError::NotPresent)) => true,
            (_, Ok("0")) => false,
            _ => return Err("RCC_INCLUDE_USAGE must be 0 or 1"),
        };
        let timeout = match env::var("RCC_TIMEOUT_SECONDS") {
            Err(env::VarError::NotPresent) => 90,
            v => v
                .ok()
                .and_then(|s| s.parse().ok())
                .filter(|n| (1..=600).contains(n))
                .ok_or("RCC_TIMEOUT_SECONDS must be 1..600")?,
        };
        Ok(Self {
            diagnostics,
            protocol,
            window: crate::context::window()?,
            endpoint,
            key,
            model: selected.model.clone(),
            include_usage,
            timeout: Duration::from_secs(timeout),
        })
    }
}

pub fn doctor(
    selection: Result<&Selection, &'static str>,
    rcc: crate::permissions::RccStatus,
) -> bool {
    println!(
        "rcc {} {}-{} | offline checks",
        env!("CARGO_PKG_VERSION"),
        env::consts::OS,
        env::consts::ARCH
    );
    let cwd = env::current_dir().is_ok_and(|p| p.is_dir());
    let home = env::var_os(if cfg!(windows) {
        "LOCALAPPDATA"
    } else {
        "HOME"
    })
    .map(std::path::PathBuf::from)
    .is_some_and(|p| p.is_absolute() && p.is_dir());
    println!("working_directory={cwd} storage_parent={home}");
    let ok = match selection.and_then(Config::load) {
        Ok(c) => {
            println!(
                "configuration=ok provider={} transport={} include_usage={} network=untested",
                c.protocol.name(),
                c.endpoint.scheme(),
                c.include_usage
            );
            cwd && home
        }
        Err(msg) => {
            println!("configuration=invalid: {msg}");
            false
        }
    };
    let rcc_ok = !matches!(&rcc, crate::permissions::RccStatus::Invalid(_));
    match rcc {
        crate::permissions::RccStatus::Loaded { path, bytes } => {
            println!("rcc_md=loaded source={} bytes={bytes}", path.display());
        }
        crate::permissions::RccStatus::Disabled => println!("rcc_md=disabled"),
        crate::permissions::RccStatus::Absent => println!("rcc_md=absent"),
        crate::permissions::RccStatus::Invalid(message) => println!("rcc_md=invalid: {message}"),
    }
    ok && rcc_ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_rules() {
        for p in [Protocol::OpenAi, Protocol::Anthropic] {
            for base in [
                "",
                "http://example.com",
                "https://a:b@example.com",
                "https://a?q",
                "https://a#f",
                "https://a\n",
            ] {
                assert!(endpoint(base, p).is_none());
            }
            for base in [
                "https://example.com/v1/",
                "http://127.0.0.1:80",
                "http://[::1]",
            ] {
                assert!(
                    endpoint(base, p)
                        .unwrap()
                        .path()
                        .ends_with(if p == Protocol::OpenAi {
                            "/chat/completions"
                        } else {
                            "/v1/messages"
                        })
                );
            }
        }
    }
    #[test]
    fn model_aliases() {
        assert_eq!(
            Selection::parse("openai:local:7b").unwrap().model,
            "local:7b"
        );
        for s in ["anthropic:", "unknown", "openai:x y"] {
            assert!(Selection::parse(s).is_err());
        }
    }
}
