export interface LogEntry {
  time: string
  source: string
  message: string
}

export interface LogStreamHandle {
  close: () => void
}

export function openLogStream(
  url: string,
  onLog: (entry: LogEntry) => void,
  onError: (message: string) => void,
  onClose?: () => void,
): LogStreamHandle {
  const source = new EventSource(url)
  source.addEventListener('log', (event) => {
    try {
      onLog(JSON.parse((event as MessageEvent).data))
    } catch {
      // 忽略无法解析的行
    }
  })
  source.addEventListener('error', (event) => {
    const data = (event as MessageEvent).data
    if (data) {
      // 服务端主动发送的 event: error 表示数据源不可读，不再自动重连
      onError(String(data))
      source.close()
      onClose?.()
    }
  })
  return { close: () => source.close() }
}

export interface PullProgress {
  status?: string
  id?: string
}

export function openPullStream(
  image: string,
  onProgress: (progress: PullProgress) => void,
  onError: (message: string) => void,
  onEnd: () => void,
): LogStreamHandle {
  const source = new EventSource(
    `/api/docker/images/pull/stream?image=${encodeURIComponent(image)}`,
  )
  source.addEventListener('progress', (event) => {
    try {
      onProgress(JSON.parse((event as MessageEvent).data))
    } catch {
      // 忽略
    }
  })
  source.addEventListener('error', (event) => {
    const data = (event as MessageEvent).data
    if (data) {
      onError(String(data))
      source.close()
    }
  })
  source.addEventListener('end', () => {
    onEnd()
    source.close()
  })
  return { close: () => source.close() }
}
