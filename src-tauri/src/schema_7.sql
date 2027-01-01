-- Clips and recordings saved at full size that are still to be made smaller. That waits until you've stopped playing, which
-- can be after MEGAN has been closed and opened again, so it's kept here. A row goes once there's nothing left to do for it.
CREATE TABLE shrinks (
  clip_id INTEGER PRIMARY KEY REFERENCES clips(id) ON DELETE CASCADE,
  status TEXT NOT NULL DEFAULT 'queued' CHECK (status IN ('queued','running')),
  mbps INTEGER NOT NULL,
  size INTEGER NOT NULL,                      -- the full-size file: if it's no longer this big, it's left alone
  recording INTEGER NOT NULL DEFAULT 0,
  attempts INTEGER NOT NULL DEFAULT 0
);
