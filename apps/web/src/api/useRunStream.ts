import { useEffect, useState } from 'react';
import { followRun, type ConnectionState } from './stream';
import { emptyTimeline, type Timeline } from './timeline';

export function useRunStream(runId: string | null) {
  const [timeline, setTimeline] = useState<Timeline>(() => emptyTimeline(runId));
  const [connection, setConnection] = useState<ConnectionState>({ mode: 'connecting', lastEventAt: null });
  useEffect(() => {
    setTimeline(emptyTimeline(runId));
    setConnection({ mode: 'connecting', lastEventAt: null });
    if (!runId) return;
    // A fresh browser reconstructs from sequence zero.
    return followRun(runId, { onTimeline: setTimeline, onConnection: setConnection });
  }, [runId]);
  return { timeline, connection };
}
