use reqwest::Url;
use std::{env, net::IpAddr};

pub struct Config {
    pub window: usize,
    pub endpoint: Url,
    pub model: String,
    pub key: String,
    pub include_usage: bool,
}

fn endpoint(base: &str) -> Option<Url> {
    if base.trim() != base || base.chars().any(char::is_control) {
        return None;
    }
    let url = Url::parse(&format!("{}/chat/completions", base.trim_end_matches('/'))).ok()?;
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
    Some(url)
}

impl Config {
    pub fn load() -> Result<Self, &'static str> {
        let base = match env::var("OPENAI_BASE_URL") {
            Ok(s) => s,
            Err(env::VarError::NotPresent) => "https://api.openai.com/v1".to_string(),
            _ => return Err("Invalid OPENAI_BASE_URL"),
        };
        let endpoint = endpoint(&base).ok_or("Invalid OPENAI_BASE_URL")?;
        let key = env::var("OPENAI_API_KEY")
            .ok()
            .filter(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_graphic()))
            .ok_or("Missing or invalid OPENAI_API_KEY")?;
        let model = env::var("OPENAI_MODEL")
            .ok()
            .filter(|v| !v.trim().is_empty() && !v.chars().any(char::is_control))
            .ok_or("Missing or invalid OPENAI_MODEL")?;
        let include_usage = match env::var("RCC_INCLUDE_USAGE").as_deref() {
            Ok("1") | Err(env::VarError::NotPresent) => true,
            Ok("0") => false,
            _ => return Err("RCC_INCLUDE_USAGE must be 0 or 1"),
        };
        Ok(Self {
            window: crate::context::window()?,
            endpoint,
            key,
            model,
            include_usage,
        })
    }
}

pub fn doctor() -> bool {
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
    match Config::load() {
        Ok(c) => {
            println!(
                "configuration=ok transport={} include_usage={} network=untested",
                c.endpoint.scheme(),
                c.include_usage
            );
            cwd && home
        }
        Err(msg) => {
            println!("configuration=invalid: {msg}");
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn endpoint_rules() {
        for base in [
            "",
            "http://example.com",
            "https://a:b@example.com",
            "https://a?q",
            "https://a#f",
            "https://a\n",
        ] {
            assert!(endpoint(base).is_none());
        }
        for base in [
            "https://example.com/v1/",
            "http://127.0.0.1:80",
            "http://[::1]",
        ] {
            assert!(
                endpoint(base)
                    .unwrap()
                    .path()
                    .ends_with("/chat/completions")
            );
        }
    }
}
