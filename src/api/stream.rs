use crate::docker::DockerClient;
use crate::errors::AppError;
use axum::response::sse::{Event, KeepAlive, Sse};
use bollard::container::LogOutput;
use bollard::query_parameters::CreateImageOptionsBuilder;
use chrono::{DateTime, Local, NaiveDate};
use futures::StreamExt;
use std::convert::Infallible;
use std::time::Duration;

pub fn day_range(date: Option<&str>) -> Result<(DateTime<Local>, DateTime<Local>), AppError> {
    let day = match date {
        Some(text) => NaiveDate::parse_from_str(text, "%Y-%m-%d")
            .map_err(|_| AppError::bad_request("日期格式应为 YYYY-MM-DD"))?,
        None => Local::now().date_naive(),
    };
    let next = day
        .succ_opt()
        .ok_or_else(|| AppError::bad_request("日期超出范围"))?;
    Ok((local_midnight(day)?, local_midnight(next)?))
}

fn local_midnight(day: NaiveDate) -> Result<DateTime<Local>, AppError> {
    day.and_hms_opt(0, 0, 0)
        .and_then(|naive| naive.and_local_timezone(Local).earliest())
        .ok_or_else(|| AppError::bad_request("日期超出范围"))
}

pub const DEFAULT_LOG_LIMIT: usize = 200;
pub const MAX_LOG_LIMIT: usize = 500;

pub fn log_limit(value: Option<usize>) -> Result<usize, AppError> {
    match value {
        None => Ok(DEFAULT_LOG_LIMIT),
        Some(n) if (1..=MAX_LOG_LIMIT).contains(&n) => Ok(n),
        Some(_) => Err(AppError::bad_request(format!(
            "limit 需在 1 到 {MAX_LOG_LIMIT} 之间"
        ))),
    }
}

pub fn log_before(value: Option<String>) -> Result<Option<String>, AppError> {
    match value.map(|text| text.trim().to_string()) {
        Some(text) if text.is_empty() => Ok(None),
        Some(text) if text.len() > 1024 => Err(AppError::bad_request("before 参数过长")),
        other => Ok(other),
    }
}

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
