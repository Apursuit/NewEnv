use crate::error::{NewEnvError, Result};
use serde::Deserialize;
use std::collections::BTreeMap;

const MANIFEST_JSON: &str = include_str!("../../../assets/manifests/manifest.json");

#[derive(Debug, Clone)]
pub struct ArtifactSpec {
    pub runtime: String,
    pub version: String,
    pub variant: String,
    pub channel: String,
    pub archive: String,
    pub strip_prefix: String,
    pub size: u64,
    pub sha256: String,
    pub sources: Vec<SourceSpec>,
    pub file_name: String,
    pub target: Option<String>,
    pub post_install: Vec<String>,
}

#[derive(Debug, Clone)]
pub struct SourceSpec {
    pub id: String,
    pub url: String,
    pub priority: u32,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Manifest {
    schema_version: u32,
    #[allow(dead_code)]
    generated_at: String,
    runtimes: BTreeMap<String, RuntimeManifest>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RuntimeManifest {
    #[allow(dead_code)]
    display_name: String,
    #[allow(dead_code)]
    homepage: Option<String>,
    versions: Vec<VersionEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VersionEntry {
    version: String,
    channel: String,
    variants: Vec<VariantEntry>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct VariantEntry {
    id: String,
    #[allow(dead_code)]
    arch: String,
    #[allow(dead_code)]
    flavor: String,
    #[allow(dead_code)]
    display_name: String,
    artifact: Artifact,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Artifact {
    archive: String,
    strip_prefix: String,
    size: u64,
    sha256: String,
    #[serde(default)]
    file_name: Option<String>,
    #[serde(default)]
    target: Option<String>,
    sources: Vec<Source>,
    #[serde(default)]
    post_install: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Source {
    id: String,
    url: String,
    priority: u32,
    #[allow(dead_code)]
    region: Option<String>,
}

pub fn php_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("php")
}

pub fn python_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("python")
}

pub fn go_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("go")
}

pub fn java_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("java")
}

pub fn nginx_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("nginx")
}

pub fn tomcat_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("tomcat")
}

pub fn caddy_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("caddy")
}

pub fn mariadb_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("mariadb")
}

pub fn postgresql_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("postgresql")
}

pub fn sqlite_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("sqlite")
}

pub fn nodejs_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("nodejs")
}

pub fn mysql_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("mysql")
}

pub fn llvm_mingw_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("llvm-mingw")
}

pub fn maven_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("maven")
}

pub fn composer_version_channels() -> Result<Vec<(String, String)>> {
    runtime_version_channels("composer")
}

fn runtime_version_channels(runtime_id: &str) -> Result<Vec<(String, String)>> {
    let manifest = load_manifest()?;
    let runtime = manifest
        .runtimes
        .get(runtime_id)
        .ok_or_else(|| NewEnvError::NotFound(format!("manifest has no {runtime_id} runtime")))?;
    Ok(runtime
        .versions
        .iter()
        .map(|entry| (entry.version.clone(), entry.channel.clone()))
        .collect())
}

fn load_manifest() -> Result<Manifest> {
    let manifest: Manifest = serde_json::from_str(MANIFEST_JSON)?;
    if manifest.schema_version != 1 {
        return Err(NewEnvError::Unsupported(format!(
            "unsupported manifest schemaVersion: {}",
            manifest.schema_version
        )));
    }
    Ok(manifest)
}

/// Which artifact a download file name belongs to, if any.
///
/// Used to label partially downloaded files with their runtime, version and
/// variant. Returns `None` for files that no longer match the manifest, which
/// is expected when a version is dropped or a package is renamed upstream.
pub fn artifact_owner(file_name: &str) -> Option<ArtifactOwner> {
    find_owner(|candidate| candidate == file_name)
}

/// Same as [`artifact_owner`], matching on the file stem.
///
/// Partial downloads are named with `Path::with_extension("part")`, which
/// replaces the original extension (`archive.zip` → `archive.part`). The
/// original extension is gone, so the stem is the only link back to the
/// manifest entry.
pub fn artifact_owner_by_stem(stem: &str) -> Option<ArtifactOwner> {
    find_owner(|candidate| stem_of(candidate) == stem)
}

fn stem_of(file_name: &str) -> &str {
    match file_name.rsplit_once('.') {
        Some((stem, _)) => stem,
        None => file_name,
    }
}

fn find_owner(matches: impl Fn(&str) -> bool) -> Option<ArtifactOwner> {
    let manifest = load_manifest().ok()?;
    for (runtime, spec) in &manifest.runtimes {
        for version in &spec.versions {
            for variant in &version.variants {
                // The download file name uses `fileName` when present, otherwise
                // the primary source URL, matching `runtime_artifact`.
                let candidate = if let Some(name) = &variant.artifact.file_name {
                    name.clone()
                } else {
                    let primary = variant
                        .artifact
                        .sources
                        .iter()
                        .min_by_key(|source| source.priority)?;
                    primary.url.rsplit('/').next()?.to_string()
                };
                if !matches(&candidate) {
                    continue;
                }
                return Some(ArtifactOwner {
                    file_name: candidate,
                    runtime: runtime.clone(),
                    version: version.version.clone(),
                    variant: variant.id.clone(),
                    size: variant.artifact.size,
                });
            }
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ArtifactOwner {
    pub file_name: String,
    pub runtime: String,
    pub version: String,
    pub variant: String,
    pub size: u64,
}

pub fn php_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    let mut artifact = runtime_artifact("php", version, variant)?;
    let mut fallbacks = Vec::new();
    for source in &artifact.sources {
        let Some(url) = php_archive_fallback_url(&source.url) else {
            continue;
        };
        if artifact
            .sources
            .iter()
            .chain(fallbacks.iter())
            .any(|existing: &SourceSpec| existing.url == url)
        {
            continue;
        }
        fallbacks.push(SourceSpec {
            id: "official-archive".into(),
            url,
            priority: source.priority.saturating_add(10),
        });
    }
    artifact.sources.extend(fallbacks);
    Ok(artifact)
}

/// PHP releases move from `releases/` to `releases/archives/` after a new
/// patch is published. Keep an archive fallback source for every current-path
/// PHP manifest URL so stale manifests degrade to the archive instead of 404.
fn php_archive_fallback_url(url: &str) -> Option<String> {
    const MARKER: &str = "/releases/";
    let marker = url.find(MARKER)?;
    let rest = &url[marker + MARKER.len()..];
    if rest.starts_with("archives/") || !rest.ends_with(".zip") {
        return None;
    }
    Some(format!("{}{}archives/{}", &url[..marker], MARKER, rest))
}

pub fn python_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("python", version, variant)
}

pub fn go_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("go", version, variant)
}

pub fn java_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("java", version, variant)
}

pub fn nginx_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("nginx", version, variant)
}

pub fn tomcat_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("tomcat", version, variant)
}

pub fn caddy_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("caddy", version, variant)
}

pub fn mariadb_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("mariadb", version, variant)
}

pub fn postgresql_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("postgresql", version, variant)
}

pub fn sqlite_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("sqlite", version, variant)
}

pub fn nodejs_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("nodejs", version, variant)
}

pub fn mysql_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("mysql", version, variant)
}

pub fn llvm_mingw_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("llvm-mingw", version, variant)
}

pub fn maven_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("maven", version, variant)
}

pub fn composer_artifact(version: &str, variant: &str) -> Result<ArtifactSpec> {
    runtime_artifact("composer", version, variant)
}

pub fn runtime_version_variant(runtime_id: &str, version: &str) -> Result<Option<String>> {
    let manifest = load_manifest()?;
    Ok(manifest
        .runtimes
        .get(runtime_id)
        .and_then(|runtime| runtime.versions.iter().find(|entry| entry.version == version))
        .and_then(|entry| entry.variants.first())
        .map(|variant| variant.id.clone()))
}

pub fn runtime_artifact(runtime_id: &str, version: &str, variant: &str) -> Result<ArtifactSpec> {
    let manifest = load_manifest()?;
    let runtime = manifest
        .runtimes
        .get(runtime_id)
        .ok_or_else(|| NewEnvError::NotFound(format!("manifest has no {runtime_id} runtime")))?;

    let version_entry = runtime
        .versions
        .iter()
        .find(|entry| entry.version == version)
        .ok_or_else(|| {
            NewEnvError::NotFound(format!("{runtime_id} {version} is not in manifest"))
        })?;

    let variant_entry = version_entry
        .variants
        .iter()
        .find(|entry| entry.id == variant)
        .ok_or_else(|| {
            NewEnvError::NotFound(format!(
                "{runtime_id} {version} variant {variant} is not in manifest"
            ))
        })?;

    let sources = variant_entry
        .artifact
        .sources
        .iter()
        .map(|source| SourceSpec {
            id: source.id.clone(),
            url: source.url.clone(),
            priority: source.priority,
        })
        .collect::<Vec<_>>();

    let primary = sources
        .iter()
        .min_by_key(|source| source.priority)
        .ok_or_else(|| NewEnvError::NotFound("artifact has no sources".into()))?;

    let file_name = match &variant_entry.artifact.file_name {
        Some(name) => name.clone(),
        None => primary
            .url
            .rsplit('/')
            .next()
            .filter(|name| !name.is_empty())
            .ok_or_else(|| NewEnvError::Unsupported("artifact URL has no file name".into()))?
            .to_string(),
    };

    Ok(ArtifactSpec {
        runtime: runtime_id.into(),
        version: version_entry.version.clone(),
        variant: variant_entry.id.clone(),
        channel: version_entry.channel.clone(),
        archive: variant_entry.artifact.archive.clone(),
        strip_prefix: variant_entry.artifact.strip_prefix.clone(),
        size: variant_entry.artifact.size,
        sha256: variant_entry.artifact.sha256.clone(),
        sources,
        file_name,
        target: variant_entry.artifact.target.clone(),
        post_install: variant_entry.artifact.post_install.clone(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn php_archive_fallback_url_inserts_archives() {
        assert_eq!(
            php_archive_fallback_url(
                "https://downloads.php.net/~windows/releases/php-9.0.0-nts-Win32-vs18-x64.zip"
            )
            .as_deref(),
            Some(
                "https://downloads.php.net/~windows/releases/archives/php-9.0.0-nts-Win32-vs18-x64.zip"
            )
        );
        assert_eq!(
            php_archive_fallback_url(
                "https://downloads.php.net/~windows/releases/archives/php-8.6.0-nts-Win32-vs18-x64.zip"
            ),
            None
        );
        let artifact = php_artifact("8.6.0", "nts-x64").unwrap();
        assert!(artifact.sources.iter().any(|source| source.id == "official"));
        assert!(
            artifact
                .sources
                .iter()
                .all(|source| !source.url.contains("/releases/archives/")
                    || source.id == "official-archive" || source.id == "official")
        );
    }

    #[test]
    fn java_artifact_is_manifested() {
        let channels = java_version_channels().unwrap();
        assert_eq!(channels.len(), 12);
        for expected in [
            "27.0.1.1+4",
            "26.0.2.1+1",
            "25.0.5.1+2",
            "21.0.13.1+2",
            "17.0.21.1+2",
            "11.0.33.1+1",
            "8u514-b01",
            "8u512-b09",
            "8u504-b01",
            "8u502-b07",
            "8u492-b09",
            "8u482-b08",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing java version {expected}"
            );
        }
        assert!(channels.iter().all(|(_, channel)| channel == "stable"));

        let artifact = java_artifact("27.0.1.1+4", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk-27.0.1.1+4/");
        assert_eq!(artifact.size, 142_778_498);
        assert_eq!(artifact.sources.len(), 2);
        assert!(artifact.sources.iter().any(|source| source.id == "proxy"));
        assert!(artifact.sources.iter().any(|source| source.id == "official"));

        let artifact = java_artifact("26.0.2.1+1", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk-26.0.2.1+1/");
        assert_eq!(artifact.size, 144_393_579);
        assert_eq!(artifact.sources.len(), 2);

        let artifact = java_artifact("11.0.33.1+1", "temurin-x64").unwrap();
        assert_eq!(artifact.archive, "zip");
        assert_eq!(artifact.strip_prefix, "jdk-11.0.33.1+1/");
        assert_eq!(artifact.size, 199_546_220);
        assert_eq!(artifact.sources.len(), 6);
        assert!(
            artifact
                .sources
                .iter()
                .any(|source| source.id == "official")
        );
        assert!(artifact.sources.iter().any(|source| source.id == "ustc"));

        let artifact = java_artifact("17.0.21.1+2", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk-17.0.21.1+2/");
        assert_eq!(artifact.size, 191_150_540);
        assert_eq!(artifact.sources.len(), 5);
        for mirror in ["tuna", "lzu", "nju"] {
            assert!(
                artifact.sources.iter().any(|source| source.id == mirror),
                "17 missing {mirror} mirror"
            );
        }

        let artifact = java_artifact("21.0.13.1+2", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk-21.0.13.1+2/");
        assert_eq!(artifact.size, 205_447_663);
        assert_eq!(artifact.sources.len(), 5);

        let artifact = java_artifact("25.0.5.1+2", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk-25.0.5.1+2/");
        assert_eq!(artifact.size, 141_295_462);
        assert_eq!(artifact.sources.len(), 6);

        let artifact = java_artifact("8u514-b01", "temurin-x64").unwrap();
        assert_eq!(artifact.channel, "stable");
        assert_eq!(artifact.strip_prefix, "jdk8u514-b01/");
        assert_eq!(artifact.size, 106_534_452);
        assert_eq!(artifact.sources.len(), 6);

        let artifact = java_artifact("8u512-b09", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk8u512-b09/");
        assert_eq!(artifact.size, 106_490_535);
        assert_eq!(artifact.sources.len(), 2);

        let artifact = java_artifact("8u504-b01", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk8u504-b01/");
        assert_eq!(artifact.size, 106_457_258);
        assert_eq!(artifact.sources.len(), 2);

        let artifact = java_artifact("8u502-b07", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk8u502-b07/");
        assert_eq!(artifact.size, 106_454_869);
        assert_eq!(artifact.sources.len(), 2);

        let artifact = java_artifact("8u492-b09", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk8u492-b09/");
        assert_eq!(artifact.size, 106_462_632);
        assert_eq!(artifact.sources.len(), 2);

        let artifact = java_artifact("8u482-b08", "temurin-x64").unwrap();
        assert_eq!(artifact.strip_prefix, "jdk8u482-b08/");
        assert_eq!(artifact.size, 106_448_448);
        assert_eq!(artifact.sources.len(), 2);
    }

    #[test]
    fn go_versions_are_manifested() {
        let channels = go_version_channels().unwrap();
        assert_eq!(channels.len(), 9);
        for expected in [
            "1.27.5", "1.26.12", "1.25.14", "1.25.9", "1.24.13", "1.23.12", "1.22.12",
            "1.21.13", "1.20.14",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing go version {expected}"
            );
        }
        let current = go_artifact("1.27.5", "amd64").unwrap();
        assert_eq!(current.channel, "stable");
        assert_eq!(current.size, 79_174_232);
        assert_eq!(current.sources.len(), 3);
        assert!(current.sources.iter().any(|source| source.id == "nju"));
        let legacy = go_artifact("1.24.13", "amd64").unwrap();
        assert_eq!(legacy.channel, "legacy");
        assert_eq!(legacy.size, 87_295_983);
        assert_eq!(legacy.sources.len(), 3);
        let old = go_artifact("1.20.14", "amd64").unwrap();
        assert_eq!(old.size, 114_273_182);
    }

    #[test]
    fn nodejs_versions_are_manifested() {
        let channels = nodejs_version_channels().unwrap();
        assert_eq!(channels.len(), 7);
        for expected in [
            "26.15.0", "24.24.0", "22.24.0", "20.20.2", "18.20.8", "16.20.2", "14.21.3",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing nodejs version {expected}"
            );
        }
        let current = nodejs_artifact("26.15.0", "windows-x64").unwrap();
        assert_eq!(current.channel, "lts");
        assert_eq!(current.size, 41_178_511);
        assert_eq!(current.sources.len(), 6);
        assert!(current.sources.iter().any(|source| source.id == "tencent"));
        assert!(current.sources.iter().any(|source| source.id == "nju"));
        assert!(current.sources.iter().any(|source| source.id == "npmmirror"));
        assert!(current.sources.iter().any(|source| source.id == "huaweicloud"));

        let no_huawei = nodejs_artifact("24.24.0", "windows-x64").unwrap();
        assert_eq!(no_huawei.sources.len(), 5);
        assert!(!no_huawei.sources.iter().any(|source| source.id == "huaweicloud"));

        let legacy = nodejs_artifact("14.21.3", "windows-x64").unwrap();
        assert_eq!(legacy.channel, "legacy");
        assert_eq!(legacy.size, 29_088_388);
        assert_eq!(legacy.sources.len(), 6);
    }

    #[test]
    fn python_versions_are_manifested() {
        let channels = python_version_channels().unwrap();
        assert_eq!(channels.len(), 6);
        for expected in [
            "3.15.3",
            "3.14.11",
            "3.13.17",
            "3.12.10",
            "3.11.9",
            "2.7.18",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing python version {expected}"
            );
        }

        let standalone = python_artifact("3.15.3", "standalone-x64").unwrap();
        assert_eq!(standalone.channel, "stable");
        assert_eq!(standalone.archive, "tar.gz");
        assert_eq!(standalone.strip_prefix, "python/");
        assert_eq!(
            standalone.file_name,
            "cpython-3.15.3+20261215-x86_64-pc-windows-msvc-install_only_stripped.tar.gz"
        );
        assert_eq!(standalone.size, 24_898_044);
        assert_eq!(standalone.sources.len(), 5);
        assert_eq!(standalone.sources[0].id, "proxy");
        assert_eq!(standalone.sources[1].id, "npmmirror");
        assert_eq!(standalone.sources[2].id, "nju");
        assert_eq!(standalone.sources[3].id, "lzu");
        assert_eq!(standalone.sources[4].id, "official");
        assert!(
            standalone.sources[1]
                .url
                .starts_with("https://cdn.npmmirror.com/binaries/python-build-standalone/20261215/")
        );
        assert!(
            standalone.sources[2]
                .url
                .starts_with("https://mirror.nju.edu.cn/github-release/astral-sh/python-build-standalone/20261215/")
        );
        assert!(
            standalone.sources[3]
                .url
                .starts_with("https://mirror.lzu.edu.cn/github-release/astral-sh/python-build-standalone/20261215/")
        );

        for version in ["3.15.3", "3.14.11", "3.13.17", "3.12.10", "3.11.9"] {
            let artifact = python_artifact(version, "standalone-x64").unwrap();
            assert_eq!(artifact.archive, "tar.gz");
            assert_eq!(artifact.strip_prefix, "python/");
            assert_eq!(artifact.sources[0].id, "proxy");
            assert!(artifact.sources.iter().any(|source| source.id == "npmmirror"));
            assert!(artifact.sources.iter().any(|source| source.id == "official"));
            assert_eq!(
                runtime_version_variant("python", version)
                    .unwrap()
                    .as_deref(),
                Some("standalone-x64")
            );
            assert!(python_artifact(version, "embeddable-x64").is_err());
        }

        for version in ["3.15.3", "3.14.11", "3.13.17"] {
            let artifact = python_artifact(version, "standalone-x64").unwrap();
            assert!(artifact.sources.iter().any(|source| source.id == "nju"));
            assert!(artifact.sources.iter().any(|source| source.id == "lzu"));
            assert_eq!(artifact.sources.len(), 5);
        }
        for version in ["3.12.10", "3.11.9"] {
            let artifact = python_artifact(version, "standalone-x64").unwrap();
            assert!(!artifact.sources.iter().any(|source| source.id == "nju"));
            assert!(!artifact.sources.iter().any(|source| source.id == "lzu"));
            assert_eq!(artifact.sources.len(), 3);
        }

        for version in ["3.10.11", "3.9.13", "3.8.10", "3.7.9", "3.6.8", "3.5.4"] {
            assert!(python_artifact(version, "standalone-x64").is_err());
            assert!(python_artifact(version, "embeddable-x64").is_err());
            assert!(runtime_version_variant("python", version).unwrap().is_none());
        }

        assert_eq!(
            runtime_version_variant("python", "2.7.18")
                .unwrap()
                .as_deref(),
            Some("nuget-x64")
        );
        let python2 = python_artifact("2.7.18", "nuget-x64").unwrap();
        assert_eq!(python2.channel, "legacy");
        assert_eq!(python2.strip_prefix, "tools/");
        assert_eq!(python2.file_name, "python2.2.7.18.nupkg");
        assert_eq!(python2.size, 11_528_291);
        assert_eq!(python2.sources.len(), 2);
        assert_eq!(python2.sources[0].id, "nuget");
        assert_eq!(python2.sources[1].id, "nuget-cn");
    }

    #[test]
    fn maven_versions_are_manifested() {
        let channels = maven_version_channels().unwrap();
        assert_eq!(channels.len(), 5);
        for expected in ["3.10.3", "3.9.16", "3.9.15", "3.9.13", "3.8.8"] {
            assert!(channels.iter().any(|(version, _)| version == expected));
        }
        let current = maven_artifact("3.10.3", "windows-x64").unwrap();
        assert_eq!(current.channel, "stable");
        assert_eq!(current.archive, "zip");
        assert_eq!(current.strip_prefix, "apache-maven-3.10.3/");
        assert_eq!(current.file_name, "apache-maven-3.10.3-bin.zip");
        assert_eq!(current.size, 9_439_663);
        assert_eq!(current.sources.len(), 8);
        assert_eq!(current.sources[0].id, "aliyun");
        for mirror in [
            "aliyun",
            "tencent",
            "huaweicloud",
            "tuna",
            "nju",
            "bfsu",
            "official",
            "official-archive",
        ] {
            assert!(current.sources.iter().any(|source| source.id == mirror));
        }
        let older = maven_artifact("3.9.15", "windows-x64").unwrap();
        assert_eq!(older.sources.len(), 2);
        assert_eq!(older.sources[0].id, "huaweicloud");
        assert_eq!(older.sources[1].id, "official-archive");
    }

    #[test]
    fn composer_versions_are_manifested() {
        let channels = composer_version_channels().unwrap();
        assert_eq!(channels.len(), 10);
        for expected in [
            "2.11.4", "2.9.8", "2.9.7", "2.9.6", "2.9.5", "2.9.4", "2.8.6", "2.8.1",
            "2.8.0", "2.2.9",
        ] {
            assert!(channels.iter().any(|(version, _)| version == expected));
        }
        let latest = composer_artifact("2.11.4", "phar").unwrap();
        assert_eq!(latest.channel, "stable");
        assert_eq!(latest.archive, "file");
        assert_eq!(latest.strip_prefix, "");
        assert_eq!(latest.target.as_deref(), Some("composer.phar"));
        assert_eq!(latest.file_name, "composer-2.11.4.phar");
        assert_eq!(latest.size, 3_846_884);
        assert_eq!(latest.sources.len(), 3);
        assert_eq!(latest.sources[0].id, "proxy");
        assert_eq!(latest.sources[1].id, "tencent");
        assert_eq!(latest.sources[2].id, "official");

        let older = composer_artifact("2.9.8", "phar").unwrap();
        assert_eq!(older.target.as_deref(), Some("composer.phar"));
        assert_eq!(older.file_name, "composer-2.9.8.phar");
        assert_eq!(older.sources.len(), 2);
        assert_eq!(older.sources[0].id, "proxy");
        assert_eq!(older.sources[1].id, "official");

        let legacy = composer_artifact("2.2.9", "phar").unwrap();
        assert_eq!(legacy.channel, "legacy");
        assert_eq!(legacy.file_name, "composer-2.2.9.phar");

        let owner = artifact_owner("composer-2.11.4.phar").unwrap();
        assert_eq!(owner.runtime, "composer");
        assert_eq!(owner.version, "2.11.4");
    }

    #[test]
    fn tomcat_versions_are_manifested() {
        let channels = tomcat_version_channels().unwrap();
        assert_eq!(channels.len(), 15);
        for expected in [
            "5.5.36", "6.0.53", "7.0.79", "7.0.99", "7.0.109", "8.0.52", "8.0.53",
            "8.5.50", "8.5.100", "9.0.30", "9.0.125", "10.0.0", "10.0.27", "10.1.63",
            "11.0.30",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing tomcat version {expected}"
            );
        }

        let legacy = tomcat_artifact("5.5.36", "windows-x64").unwrap();
        assert_eq!(legacy.file_name, "apache-tomcat-5.5.36.zip");
        assert_eq!(legacy.strip_prefix, "apache-tomcat-5.5.36/");
        assert_eq!(legacy.sources.len(), 1);

        let archive_only = tomcat_artifact("7.0.79", "windows-x64").unwrap();
        assert_eq!(archive_only.sources.len(), 1);

        let huawei = tomcat_artifact("8.5.50", "windows-x64").unwrap();
        assert_eq!(huawei.sources.len(), 2);
        assert!(huawei.sources.iter().any(|source| source.id == "huaweicloud"));

        let current = tomcat_artifact("11.0.30", "windows-x64").unwrap();
        assert_eq!(current.sources.len(), 4);
    }

    #[test]
    fn sqlite_versions_are_manifested() {
        let channels = sqlite_version_channels().unwrap();
        assert_eq!(channels.len(), 7);
        for expected in [
            "3.55.0", "3.54.1", "3.53.4", "3.52.0", "3.51.3", "3.50.4", "3.44.2",
        ] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing sqlite version {expected}"
            );
        }

        let current = sqlite_artifact("3.55.0", "windows-x64").unwrap();
        assert_eq!(current.archive, "zip");
        assert_eq!(current.strip_prefix, "");
        assert_eq!(current.file_name, "sqlite-tools-win-x64-3550000.zip");
        assert_eq!(current.size, 4_676_892);
        assert_eq!(current.sources.len(), 1);
        assert_eq!(current.sources[0].id, "official");

        let legacy = sqlite_artifact("3.44.2", "windows-x64").unwrap();
        assert_eq!(legacy.file_name, "sqlite-tools-win-x64-3440200.zip");
        assert_eq!(legacy.size, 4_942_061);
    }

    #[test]
    fn caddy_versions_are_manifested() {
        let channels = caddy_version_channels().unwrap();
        assert_eq!(channels.len(), 4);
        for expected in ["2.11.9", "2.11.8", "2.11.7", "2.11.4"] {
            assert!(
                channels.iter().any(|(version, _)| version == expected),
                "missing caddy version {expected}"
            );
        }

        let artifact = caddy_artifact("2.11.9", "windows-x64").unwrap();
        assert_eq!(artifact.archive, "zip");
        assert_eq!(artifact.strip_prefix, "");
        assert_eq!(artifact.file_name, "caddy_2.11.9_windows_amd64.zip");
        assert_eq!(artifact.size, 18_384_117);
        assert_eq!(artifact.sha256.len(), 64);
        assert_eq!(artifact.sources.len(), 2);
        assert_eq!(artifact.sources[0].id, "proxy");
        assert_eq!(artifact.sources[1].id, "official");
    }
}
