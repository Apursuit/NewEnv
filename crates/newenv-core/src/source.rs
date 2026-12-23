use crate::manifest::SourceSpec;
use reqwest::{blocking::Client, header::RANGE};
use std::{
    io::Read,
    time::{Duration, Instant},
};

const PROBE_BYTES: u64 = 512 * 1024;
const PROBE_SAMPLE: Duration = Duration::from_millis(1500);
const PROBE_TIMEOUT: Duration = Duration::from_secs(4);
pub(crate) const USER_AGENT: &str = concat!("newenv/", env!("CARGO_PKG_VERSION"));

/// UI/CLI metadata for a source id. Keeping this in one place avoids each
/// screen inventing its own labels and makes manifest source ids self-describing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SourceDescriptor {
    pub id: &'static str,
    pub short: &'static str,
    pub institution: &'static str,
    pub official: bool,
}

const SOURCES: &[SourceDescriptor] = &[
    SourceDescriptor {
        id: "official",
        short: "官网",
        institution: "",
        official: true,
    },
    SourceDescriptor {
        id: "official-archive",
        short: "官网",
        institution: "",
        official: true,
    },
    SourceDescriptor {
        id: "tuna",
        short: "TUNA",
        institution: "清华大学",
        official: false,
    },
    SourceDescriptor {
        id: "ustc",
        short: "USTC",
        institution: "中国科学技术大学",
        official: false,
    },
    SourceDescriptor {
        id: "bfsu",
        short: "BFSU",
        institution: "北京外国语大学",
        official: false,
    },
    SourceDescriptor {
        id: "nju",
        short: "NJU",
        institution: "南京大学",
        official: false,
    },
    SourceDescriptor {
        id: "lzu",
        short: "LZU",
        institution: "兰州大学",
        official: false,
    },
    SourceDescriptor {
        id: "aliyun",
        short: "阿里云",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "huaweicloud",
        short: "华为云",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "huawei",
        short: "华为云",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "tencent",
        short: "腾讯云",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "npmmirror",
        short: "npmmirror",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "nuget",
        short: "NuGet 官方",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "nuget-cn",
        short: "NuGet 中国",
        institution: "",
        official: false,
    },
    SourceDescriptor {
        id: "proxy",
        short: "GitHub 代理",
        institution: "gh-proxy",
        official: false,
    },
    SourceDescriptor {
        id: "sohu",
        short: "搜狐",
        institution: "",
        official: false,
    },
];

pub fn source_descriptor(id: &str) -> Option<&'static SourceDescriptor> {
    SOURCES.iter().find(|source| source.id == id)
}

pub fn source_host(url: &str) -> &str {
    url.split("://")
        .nth(1)
        .unwrap_or(url)
        .split('/')
        .next()
        .filter(|host| !host.is_empty())
        .unwrap_or(url)
}

/// Styled pieces for source display in the UI: muted prefix, emphasized subject,
/// muted host suffix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SourceDisplayParts {
    pub prefix: String,
    pub subject: String,
    pub suffix: String,
}

impl SourceDisplayParts {
    pub fn full(&self) -> String {
        format!("{}{}{}", self.prefix, self.subject, self.suffix)
    }
}

pub fn source_display_parts(
    id: &str,
    url: &str,
    runtime_label: Option<&str>,
) -> SourceDisplayParts {
    if id == "cache" {
        return SourceDisplayParts {
            prefix: String::new(),
            subject: "本地缓存".to_string(),
            suffix: String::new(),
        };
    }
    let host = source_host(url);
    if let Some(source) = source_descriptor(id) {
        if source.official {
            return SourceDisplayParts {
                prefix: "官网：".to_string(),
                subject: runtime_label.unwrap_or("官方").to_string(),
                suffix: format!("（{host}）"),
            };
        }
        let subject = if source.institution.is_empty() {
            source.short.to_string()
        } else {
            format!("{} · {}", source.short, source.institution)
        };
        return SourceDisplayParts {
            prefix: "下载源：".to_string(),
            subject,
            suffix: format!("（{host}）"),
        };
    }
    SourceDisplayParts {
        prefix: "下载源：".to_string(),
        subject: id.to_string(),
        suffix: format!("（{host}）"),
    }
}

/// Canonical displayed source text:
/// - mirror: `下载源：TUNA · 清华大学（mirrors.tuna.tsinghua.edu.cn）`
/// - official: `官网：Go（go.dev）`
/// - cache: `本地缓存`
pub fn format_source_label(id: &str, url: &str, runtime_label: Option<&str>) -> String {
    source_display_parts(id, url, runtime_label).full()
}

#[derive(Debug, Clone)]
pub struct SourceProbe {
    pub id: String,
    pub url: String,
    pub priority: u32,
    pub bytes_per_sec: Option<u64>,
    pub error: Option<String>,
}

impl SourceProbe {
    pub fn from_source(source: &SourceSpec) -> Self {
        Self {
            id: source.id.clone(),
            url: source.url.clone(),
            priority: source.priority,
            bytes_per_sec: None,
            error: None,
        }
    }
}

pub fn probe_all(sources: &[SourceSpec]) -> Vec<SourceProbe> {
    if sources.len() <= 1 {
        return sources.iter().map(SourceProbe::from_source).collect();
    }

    let mut probes = Vec::with_capacity(sources.len());
    std::thread::scope(|scope| {
        let handles = sources
            .iter()
            .map(|source| scope.spawn(|| probe(source)))
            .collect::<Vec<_>>();
        for handle in handles {
            probes.push(handle.join().unwrap_or_else(|_| SourceProbe {
                id: "probe".into(),
                url: String::new(),
                priority: u32::MAX,
                bytes_per_sec: None,
                error: Some("probe thread panicked".into()),
            }));
        }
    });

    probes.sort_by_key(|probe| probe.priority);
    probes
}

pub fn rank(mut probes: Vec<SourceProbe>) -> Vec<SourceProbe> {
    probes.sort_by(|left, right| {
        let left_speed = left.bytes_per_sec.unwrap_or(0);
        let right_speed = right.bytes_per_sec.unwrap_or(0);
        right_speed
            .cmp(&left_speed)
            .then_with(|| left.priority.cmp(&right.priority))
    });
    probes
}

fn probe(source: &SourceSpec) -> SourceProbe {
    let mut result = SourceProbe::from_source(source);
    let client = match Client::builder()
        .user_agent(USER_AGENT)
        .connect_timeout(Duration::from_secs(3))
        .timeout(PROBE_TIMEOUT)
        .build()
    {
        Ok(client) => client,
        Err(err) => {
            result.error = Some(err.to_string());
            return result;
        }
    };

    let mut response = match client
        .get(&source.url)
        .header(RANGE, format!("bytes=0-{}", PROBE_BYTES - 1))
        .send()
    {
        Ok(response) => response,
        Err(err) => {
            result.error = Some(err.to_string());
            return result;
        }
    };

    let status = response.status();
    if !status.is_success() {
        result.error = Some(format!("HTTP {status}"));
        return result;
    }

    let started = Instant::now();
    let mut buffer = [0_u8; 32 * 1024];
    let mut received = 0_u64;
    loop {
        match response.read(&mut buffer) {
            Ok(0) => break,
            Ok(read) => {
                received += read as u64;
                if received >= PROBE_BYTES || started.elapsed() >= PROBE_SAMPLE {
                    break;
                }
            }
            Err(err) => {
                result.error = Some(format!("read: {err}"));
                return result;
            }
        }
    }

    if received == 0 {
        result.error = Some("no data received".into());
        return result;
    }

    let elapsed = started.elapsed().as_secs_f64().max(0.001);
    result.bytes_per_sec = Some((received as f64 / elapsed).round() as u64);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    fn probe(id: &str, priority: u32, speed: Option<u64>) -> SourceProbe {
        SourceProbe {
            id: id.into(),
            url: format!("https://example.invalid/{id}"),
            priority,
            bytes_per_sec: speed,
            error: None,
        }
    }

    #[test]
    fn ranks_fastest_first_and_unavailable_last() {
        let ranked = rank(vec![
            probe("official", 10, Some(1_000_000)),
            probe("mirror-a", 20, Some(8_000_000)),
            probe("broken", 5, None),
            probe("mirror-b", 30, Some(4_000_000)),
        ]);

        let order = ranked
            .iter()
            .map(|probe| probe.id.as_str())
            .collect::<Vec<_>>();
        assert_eq!(order, ["mirror-a", "mirror-b", "official", "broken"]);
    }

    #[test]
    fn breaks_speed_ties_with_priority() {
        let ranked = rank(vec![
            probe("later", 30, Some(2_000_000)),
            probe("first", 10, Some(2_000_000)),
        ]);
        assert_eq!(ranked[0].id, "first");
    }

    #[test]
    fn formats_source_labels_uniformly() {
        assert_eq!(
            format_source_label(
                "tuna",
                "https://mirrors.tuna.tsinghua.edu.cn/python/3.15.3/file.zip",
                Some("Python")
            ),
            "下载源：TUNA · 清华大学（mirrors.tuna.tsinghua.edu.cn）"
        );
        assert_eq!(
            format_source_label(
                "ustc",
                "https://mirrors.ustc.edu.cn/python/3.15.3/file.zip",
                Some("Python")
            ),
            "下载源：USTC · 中国科学技术大学（mirrors.ustc.edu.cn）"
        );
        assert_eq!(
            format_source_label(
                "lzu",
                "https://mirror.lzu.edu.cn/adoptium/8/jdk/x64/windows/file.zip",
                Some("Java")
            ),
            "下载源：LZU · 兰州大学（mirror.lzu.edu.cn）"
        );
        assert_eq!(
            format_source_label("official", "https://go.dev/dl/go1.27.5.zip", Some("Go")),
            "官网：Go（go.dev）"
        );
        assert_eq!(
            format_source_label(
                "official-archive",
                "https://windows.php.net/downloads/releases/php.zip",
                Some("PHP")
            ),
            "官网：PHP（windows.php.net）"
        );
        assert_eq!(
            format_source_label("unknown-cdn", "https://cdn.example.com/a.zip", Some("Go")),
            "下载源：unknown-cdn（cdn.example.com）"
        );
        assert_eq!(
            format_source_label("cache", "https://go.dev/dl/go1.27.5.zip", Some("Go")),
            "本地缓存"
        );

        let parts = source_display_parts(
            "tuna",
            "https://mirrors.tuna.tsinghua.edu.cn/python/3.15.3/file.zip",
            Some("Python"),
        );
        assert_eq!(parts.prefix, "下载源：");
        assert_eq!(parts.subject, "TUNA · 清华大学");
        assert_eq!(parts.suffix, "（mirrors.tuna.tsinghua.edu.cn）");

        let official = source_display_parts("official", "https://go.dev/dl/go.zip", Some("Go"));
        assert_eq!(official.prefix, "官网：");
        assert_eq!(official.subject, "Go");
        assert_eq!(official.suffix, "（go.dev）");
    }

    #[test]
    fn single_source_is_not_probed() {
        let sources = vec![SourceSpec {
            id: "official".into(),
            url: "https://example.invalid/file.zip".into(),
            priority: 10,
        }];
        let probes = probe_all(&sources);
        assert_eq!(probes.len(), 1);
        assert!(probes[0].bytes_per_sec.is_none());
        assert!(probes[0].error.is_none());
    }

    #[test]
    #[ignore = "requires network"]
    fn live_probe_python_sources() {
        let sources = vec![
            SourceSpec {
                id: "proxy".into(),
                url: "https://gh-proxy.com/https://github.com/astral-sh/python-build-standalone/releases/download/20250529/cpython-3.12.10%2B20250529-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
                    .into(),
                priority: 10,
            },
            SourceSpec {
                id: "npmmirror".into(),
                url: "https://cdn.npmmirror.com/binaries/python-build-standalone/20250529/cpython-3.12.10%2B20250529-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
                    .into(),
                priority: 20,
            },
            SourceSpec {
                id: "official".into(),
                url: "https://github.com/astral-sh/python-build-standalone/releases/download/20250529/cpython-3.12.10%2B20250529-x86_64-pc-windows-msvc-install_only_stripped.tar.gz".into(),
                priority: 30,
            },
        ];
        for probe in probe_all(&sources) {
            println!(
                "{}: speed={:?} error={:?}",
                probe.id, probe.bytes_per_sec, probe.error
            );
        }
    }
}
