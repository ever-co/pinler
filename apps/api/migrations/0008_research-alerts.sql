CREATE TABLE "alert_jobs" (
	"rule_id" uuid NOT NULL,
	"run_id" uuid NOT NULL,
	"processed" boolean DEFAULT false NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "alert_jobs_rule_id_run_id_pk" PRIMARY KEY("rule_id","run_id")
);
--> statement-breakpoint
CREATE TABLE "alert_rules" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"trigger" text NOT NULL,
	"sink_id" text NOT NULL,
	"enabled" boolean DEFAULT true NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "alert_rule_target" UNIQUE("project_id","trigger","sink_id")
);
--> statement-breakpoint
CREATE TABLE "research_alerts" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"rule_id" uuid NOT NULL,
	"run_id" uuid NOT NULL,
	"baseline_run_id" uuid,
	"trigger" text NOT NULL,
	"sink_id" text NOT NULL,
	"previous_position" integer,
	"current_position" integer,
	"observed_at" timestamp with time zone NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"read_at" timestamp with time zone,
	"delivery" text NOT NULL,
	"attempts" integer DEFAULT 0 NOT NULL,
	"available_at" timestamp with time zone DEFAULT now() NOT NULL,
	"lease" uuid,
	"delivered_at" timestamp with time zone,
	CONSTRAINT "research_alert_rule_run" UNIQUE("rule_id","run_id")
);
--> statement-breakpoint
ALTER TABLE "alert_jobs" ADD CONSTRAINT "alert_jobs_rule_id_alert_rules_id_fk" FOREIGN KEY ("rule_id") REFERENCES "public"."alert_rules"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "alert_jobs" ADD CONSTRAINT "alert_jobs_run_id_research_runs_id_fk" FOREIGN KEY ("run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "alert_rules" ADD CONSTRAINT "alert_rules_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "research_alerts" ADD CONSTRAINT "research_alerts_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "research_alerts" ADD CONSTRAINT "research_alerts_rule_id_alert_rules_id_fk" FOREIGN KEY ("rule_id") REFERENCES "public"."alert_rules"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "research_alerts" ADD CONSTRAINT "research_alerts_run_id_research_runs_id_fk" FOREIGN KEY ("run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "research_alerts" ADD CONSTRAINT "research_alerts_baseline_run_id_research_runs_id_fk" FOREIGN KEY ("baseline_run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "alert_jobs_pending" ON "alert_jobs" USING btree ("processed","created_at");--> statement-breakpoint
CREATE INDEX "research_alerts_project" ON "research_alerts" USING btree ("project_id","created_at","id");--> statement-breakpoint
CREATE INDEX "research_alerts_delivery" ON "research_alerts" USING btree ("delivery","available_at");
--> statement-breakpoint
CREATE FUNCTION pinler_queue_alert_checks() RETURNS trigger LANGUAGE plpgsql AS $$
BEGIN
  IF NEW.status NOT IN ('completed','failed') OR NEW.completed_at IS NULL THEN
    RETURN NEW;
  END IF;
  IF TG_OP = 'UPDATE' THEN
    IF OLD.status = NEW.status THEN RETURN NEW; END IF;
  END IF;
  INSERT INTO alert_jobs (rule_id,run_id)
    SELECT id,NEW.id FROM alert_rules
    WHERE project_id = NEW.project_id AND enabled
      AND ((trigger = 'run-failed' AND NEW.status = 'failed')
        OR (trigger = 'rank-changed' AND NEW.status = 'completed' AND NEW.capability = 'rank'))
    ON CONFLICT DO NOTHING;
  RETURN NEW;
END; $$;
--> statement-breakpoint
CREATE TRIGGER pinler_research_alert_jobs AFTER INSERT OR UPDATE OF status ON research_runs
FOR EACH ROW EXECUTE FUNCTION pinler_queue_alert_checks();
