CREATE TABLE "submission_campaign_targets" (
	"project_id" uuid NOT NULL,
	"destination_id" text NOT NULL,
	"state" text DEFAULT 'proposed' NOT NULL,
	"position" integer NOT NULL,
	"decided_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "submission_campaign_targets_project_id_destination_id_pk" PRIMARY KEY("project_id","destination_id")
);
--> statement-breakpoint
CREATE TABLE "submission_campaigns" (
	"project_id" uuid PRIMARY KEY NOT NULL,
	"goal" text DEFAULT 'fit' NOT NULL,
	"size" integer DEFAULT 25 NOT NULL,
	"pace_count" integer NOT NULL,
	"pace_per" text NOT NULL,
	"paused" boolean DEFAULT false NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "submission_campaign_targets" ADD CONSTRAINT "submission_campaign_targets_campaign_fk" FOREIGN KEY ("project_id") REFERENCES "public"."submission_campaigns"("project_id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "submission_campaigns" ADD CONSTRAINT "submission_campaigns_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "submission_campaign_targets_order_idx" ON "submission_campaign_targets" USING btree ("project_id","position","destination_id");