export interface LogEntry {
  time: number | null
  source: string
  message: string
}

export interface LogStreamHandle {
  close: () => void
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
