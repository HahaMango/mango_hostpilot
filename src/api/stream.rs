use crate::docker::DockerClient;
use crate::systemd::{Systemd, parse_journal_line, stream_args};
use axum::response::sse::{Event, KeepAlive, Sse};
use bollard::container::LogOutput;
use bollard::query_parameters::CreateImageOptionsBuilder;
use futures::StreamExt;
use std::convert::Infallible;
use std::process::Stdio;
use std::time::Duration;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, BufReader};
use tokio::process::Command;

pub fn sse<S>(stream: S) -> Sse<impl futures::Stream<Item = Result<Event, Infallible>>>
where
    S: futures::Stream<Item = Result<Event, Infallible>> + Send + 'static,
{
    Sse::new(stream).keep_alive(
        KeepAlive::new()
            .interval(Duration::from_secs(15))
            .text("ping"),
    )
}

pub fn journal_stream(
    _systemd: Systemd,
    name: String,
) -> impl futures::Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let mut command = Command::new("journalctl");
        command
            .args(stream_args(&name))
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        match command.spawn() {
            Ok(mut child) => {
                let mut stderr = child.stderr.take();
                let mut read_error = None;
                if let Some(stdout) = child.stdout.take() {
                    let mut lines = BufReader::new(stdout).lines();
                    loop {
                        match lines.next_line().await {
                            Ok(Some(line)) => {
                                if let Some(entry) = parse_journal_line(&line) {
                                    let data = serde_json::to_string(&entry).unwrap_or_default();
                                    yield Ok(Event::default().event("log").data(data));
                                }
                            }
                            Ok(None) => break,
                            Err(err) => {
                                read_error = Some(err.to_string());
                                break;
                            }
                        }
                    }
                }
                let mut detail = String::new();
                if let Some(stderr) = stderr.as_mut() {
                    let mut buf = Vec::new();
                    if stderr.read_to_end(&mut buf).await.is_ok() {
                        detail = String::from_utf8_lossy(&buf).trim().to_string();
                    }
                }
                if let Some(err) = read_error {
                    yield Ok(Event::default().event("error").data(err));
                    let _ = child.start_kill();
                    let _ = child.wait().await;
                } else {
                    match child.wait().await {
                        Ok(status) if !status.success() => {
                            let message = if detail.is_empty() {
                                format!("journalctl 异常退出（{}）", status.code().unwrap_or(-1))
                            } else {
                                detail
                            };
                            yield Ok(Event::default().event("error").data(message));
                        }
                        _ => {}
                    }
                }
            }
            Err(err) => {
                yield Ok(Event::default().event("error").data(err.to_string()));
            }
        }
    }
}

pub fn split_timestamp(message: &str) -> (String, String) {
    match message.split_once(' ') {
        Some((head, rest))
            if head.len() > 18
                && head.contains('T')
                && (head.ends_with('Z') || head.contains('+')) =>
        {
            (head.to_string(), rest.to_string())
        }
        _ => (String::new(), message.to_string()),
    }
}

pub fn log_output_parts(output: LogOutput) -> Option<(&'static str, String)> {
    match output {
        LogOutput::StdErr { message } => {
            Some(("stderr", String::from_utf8_lossy(&message).to_string()))
        }
        LogOutput::StdOut { message } | LogOutput::Console { message } => {
            Some(("stdout", String::from_utf8_lossy(&message).to_string()))
        }
        _ => None,
    }
}

pub fn docker_log_stream(
    client: DockerClient,
    id: String,
    follow: bool,
    tail: u32,
) -> impl futures::Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let options = crate::docker::log_stream_options(follow, tail);
        let stream = client.logs(&id, Some(options));
        futures::pin_mut!(stream);
        while let Some(item) = stream.next().await {
            match item {
                Ok(output) => {
                    if let Some((source, message)) = log_output_parts(output) {
                        let (time, message) = split_timestamp(&message);
                        let payload = serde_json::json!({
                            "time": time,
                            "source": source,
                            "message": message,
                        });
                        yield Ok(Event::default().event("log").data(payload.to_string()));
                    }
                }
                Err(err) => {
                    yield Ok(Event::default().event("error").data(err.to_string()));
                    break;
                }
            }
        }
    }
}

pub fn image_pull_stream(
    client: DockerClient,
    image: String,
) -> impl futures::Stream<Item = Result<Event, Infallible>> {
    async_stream::stream! {
        let options = CreateImageOptionsBuilder::default()
            .from_image(&image)
            .build();
        let stream = client.create_image(Some(options), None, None);
        futures::pin_mut!(stream);
        while let Some(item) = stream.next().await {
            match item {
                Ok(info) => {
                    let payload = serde_json::json!({
                        "status": info.status,
                        "id": info.id,
                        "progress_detail": info.progress_detail.map(|detail| serde_json::json!({
                            "current": detail.current,
                            "total": detail.total,
                        })),
                    });
                    yield Ok(Event::default().event("progress").data(payload.to_string()));
                }
                Err(err) => {
                    yield Ok(Event::default().event("error").data(err.to_string()));
                    return;
                }
            }
        }
        yield Ok(Event::default().event("end").data(image));
    }
}
