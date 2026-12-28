ALTER TABLE "watchlist" ADD COLUMN "source_run_id" uuid;--> statement-breakpoint
ALTER TABLE "watchlist" ADD COLUMN "source_observation" integer;--> statement-breakpoint
ALTER TABLE "watchlist" ADD CONSTRAINT "watchlist_source_run_id_research_runs_id_fk" FOREIGN KEY ("source_run_id") REFERENCES "public"."research_runs"("id") ON DELETE no action ON UPDATE no action;