ALTER TABLE "estimates" ADD COLUMN "planned_calls" integer;--> statement-breakpoint
ALTER TABLE "monthly_usage" ADD COLUMN "additional_units" integer DEFAULT 0 NOT NULL;