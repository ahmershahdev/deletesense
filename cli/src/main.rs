mod custom_scan;
mod gateway_scan;
mod scan;

use std::{path::PathBuf, process::ExitCode};

use clap::{Parser, ValueEnum};
use deletesense_engine::{Kind, Link, ResourceId};
use kube::{Client, Config, config::KubeConfigOptions};
use serde_json::{Value, json};

#[derive(Parser)]
#[command(
    bin_name = "kubectl deletesense",
    about = "Preview Kubernetes resource deletion impact",
    version
)]
struct Args {
    #[arg(value_name = "KIND/NAME", value_parser = parse_target)]
    resource: Target,
    #[arg(short, long)]
    namespace: Option<String>,
    #[arg(long)]
    context: Option<String>,
    #[arg(
        long,
        value_name = "FILE",
        help = "Read custom reference rules from a JSON file"
    )]
    rules: Option<PathBuf>,
    #[arg(short, long, value_enum, default_value = "table")]
    output: Output,
}

#[derive(Clone, Copy, ValueEnum)]
enum Output {
    Table,
    Json,
}

#[derive(Clone)]
struct Target {
    kind: Kind,
    name: String,
}

fn known_kind(value: &str) -> Option<Kind> {
    Some(match value {
        "secret" => Kind::Secret,
        "configmap" => Kind::ConfigMap,
        "service" => Kind::Service,
        "serviceaccount" => Kind::ServiceAccount,
        "role" => Kind::Role,
        "clusterrole" => Kind::ClusterRole,
        "persistentvolume" | "pv" => Kind::PersistentVolume,
        "persistentvolumeclaim" | "pvc" => Kind::PersistentVolumeClaim,
        "storageclass" => Kind::StorageClass,
        "priorityclass" => Kind::PriorityClass,
        "gateway" => Kind::Gateway,
        "pod" => Kind::Pod,
        "namespace" | "ns" => Kind::Namespace,
        _ => return None,
    })
}

fn cluster_scoped(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::ClusterRole
            | Kind::PersistentVolume
            | Kind::StorageClass
            | Kind::PriorityClass
            | Kind::Namespace
    )
}

fn preview_kind(value: &str) -> Option<Kind> {
    if let Some(kind) = known_kind(value) {
        return Some(kind);
    }
    let (kind, group) = value.split_once('.')?;
    (custom_scan::valid_source_kind(kind) && group.len() <= 253 && group.split('.').all(dns_label))
        .then(|| Kind::Custom {
            group: group.into(),
            kind: kind.into(),
        })
}

fn parse_target(value: &str) -> Result<Target, &'static str> {
    let (kind, name) = value.split_once('/').ok_or("use kind/name")?;
    let kind = preview_kind(kind).ok_or(
        "use a supported built-in kind (such as secret, service, or pod) or Kind.group for a custom resource",
    )?;
    if matches!(kind, Kind::Role | Kind::ClusterRole) {
        if matches!(name, "" | "." | "..")
            || name
                .chars()
                .any(|character| character.is_control() || matches!(character, '/' | '%'))
        {
            return Err("role name must be a printable path segment");
        }
    } else if kind == Kind::Namespace && (name.len() > 63 || !dns_label(name)) {
        return Err("namespace name must be a DNS label");
    } else if name.len() > 253 || !name.split('.').all(dns_label) {
        return Err("resource name must be a DNS subdomain");
    }
    Ok(Target {
        kind,
        name: name.into(),
    })
}

fn dns_label(value: &str) -> bool {
    let letter_or_digit = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit();
    value.bytes().next().is_some_and(letter_or_digit)
        && value.bytes().last().is_some_and(letter_or_digit)
        && value
            .bytes()
            .all(|byte| letter_or_digit(byte) || byte == b'-')
}

#[tokio::main(flavor = "current_thread")]
async fn main() -> ExitCode {
    let args = match Args::try_parse() {
        Ok(args) => args,
        Err(error) => {
            let code = if error.use_stderr() { 3 } else { 0 };
            let _ = error.print();
            return ExitCode::from(code);
        }
    };
    match run(args).await {
        Ok(code) => ExitCode::from(code),
        Err(error) => {
            eprintln!("deletesense: {error}");
            ExitCode::from(3)
        }
    }
}

async fn run(args: Args) -> Result<u8, Box<dyn std::error::Error>> {
    let rules = args
        .rules
        .as_deref()
        .map(custom_scan::RuleSet::load)
        .transpose()?
        .unwrap_or_default();
    let config = match args.context {
        Some(context) => {
            Config::from_kubeconfig(&KubeConfigOptions {
                context: Some(context),
                ..KubeConfigOptions::default()
            })
            .await?
        }
        None => Config::infer().await?,
    };
    if args
        .namespace
        .as_ref()
        .is_some_and(|name| name.len() > 63 || !dns_label(name))
    {
        return Err("namespace must be a DNS label".into());
    }
    let default_namespace = config.default_namespace.clone();
    let client = Client::try_from(config)?;
    let custom = match &args.resource.kind {
        Kind::Custom { group, kind } => match custom_scan::resolve_target(&client, group, kind)
            .await
        {
            Ok(Some(resource)) => Some(resource),
            Ok(None) => return Err(format!("{kind}.{group} is not served by this cluster").into()),
            Err(issue) => {
                let target = ResourceId::new(
                    args.resource.kind,
                    args.namespace.unwrap_or_default(),
                    args.resource.name,
                );
                return Ok(report(&target, &[], &[issue], args.output));
            }
        },
        _ => None,
    };
    let cluster = custom.as_ref().map_or_else(
        || cluster_scoped(&args.resource.kind),
        |(_, namespaced)| !namespaced,
    );
    let namespace = if cluster {
        if args.namespace.is_some() {
            return Err(format!("{} targets are cluster-scoped", args.resource.kind).into());
        }
        String::new()
    } else {
        let namespace = args.namespace.unwrap_or(default_namespace);
        if namespace.len() > 63 || !dns_label(&namespace) {
            return Err("namespace must be a DNS label".into());
        }
        namespace
    };
    let target = ResourceId::new(args.resource.kind, namespace, args.resource.name);
    let (graph, unknown) = scan::collect(
        &client,
        &target,
        &rules,
        custom.as_ref().map(|(api, _)| api),
    )
    .await?;
    let links = if target.kind == Kind::Namespace {
        graph.namespace_impact(&target.name)
    } else {
        graph.impact(&target)
    };
    Ok(report(&target, &links, &unknown, args.output))
}

fn report(target: &ResourceId, links: &[&Link], unknown: &[String], output: Output) -> u8 {
    match output {
        Output::Json => {
            let refs: Vec<_> = links.iter().map(|link| link_json(link, target)).collect();
            println!(
                "{}",
                json!({ "target": resource_json(target), "links": refs, "unknown": unknown })
            );
        }
        Output::Table => print_table(target, links, unknown),
    }
    report_code(links.len(), unknown.len())
}

fn report_code(links: usize, unknown: usize) -> u8 {
    match (links, unknown) {
        (_, 1..) => 2,
        (1.., 0) => 1,
        (0, 0) => 0,
    }
}

fn resource_json(resource: &ResourceId) -> Value {
    json!({ "kind": resource.kind.to_string(), "namespace": resource.namespace, "name": resource.name })
}

fn link_json(link: &Link, target: &ResourceId) -> Value {
    json!({
        "from": resource_json(&link.from), "to": resource_json(&link.to), "field": link.field,
        "effect": link.effect.to_string(), "direct": links_to(link, target)
    })
}

fn links_to(link: &Link, target: &ResourceId) -> bool {
    &link.to == target
        || (target.kind == Kind::Namespace && link.to.belongs_to_namespace(&target.name))
}

fn print_table(target: &ResourceId, links: &[&Link], unknown: &[String]) {
    println!("Preview for {}", target.to_string().escape_debug());
    if links.is_empty() && unknown.is_empty() {
        println!("No supported references found.");
    }
    if !links.is_empty() {
        println!(
            "{:<10} {:<11} {:<32} {:<32} FIELD",
            "RELATION", "EFFECT", "FROM", "TO"
        );
        for link in links {
            let relation = if links_to(link, target) {
                "direct"
            } else {
                "indirect"
            };
            println!(
                "{relation:<10} {:<11} {:<32} {:<32} {}",
                link.effect.to_string(),
                link.from.to_string().escape_debug().to_string(),
                link.to.to_string().escape_debug().to_string(),
                link.field
            );
        }
    }
    for gap in unknown {
        println!("Unknown: {gap}");
    }
}

#[cfg(test)]
mod tests {
    use super::{parse_target, report_code};

    #[test]
    fn target_parsing_and_report_codes_are_stable() {
        assert!(parse_target("secret/tls.example").is_ok());
        assert!(parse_target("clusterrole/system:monitoring").is_ok());
        assert!(parse_target("role/..").is_err());
        assert!(parse_target("secret/a/b").is_err());
        assert!(parse_target("service/-bad").is_err());
        assert_eq!(
            [
                report_code(0, 0),
                report_code(2, 0),
                report_code(0, 1),
                report_code(2, 1)
            ],
            [0, 1, 2, 2]
        );
    }
}
