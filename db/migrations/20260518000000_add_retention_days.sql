-- Add retention_days to cameras table
ALTER TABLE cameras
ADD COLUMN retention_days INTEGER NOT NULL DEFAULT 7;
