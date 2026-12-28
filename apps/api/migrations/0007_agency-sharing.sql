CREATE TABLE "agency_reports" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"owner_project_id" uuid NOT NULL,
	"owner_tenant" text NOT NULL,
	"title" text NOT NULL,
	"invite_hash" text,
	"invite_expires_at" timestamp with time zone,
	"share_hash" text,
	"share_expires_at" timestamp with time zone,
	"share_sources" jsonb DEFAULT '[]'::jsonb NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "agency_reports_invite_hash_unique" UNIQUE("invite_hash"),
	CONSTRAINT "agency_reports_share_hash_unique" UNIQUE("share_hash")
);
--> statement-breakpoint
CREATE TABLE "agency_sources" (
	"report_id" uuid NOT NULL,
	"project_id" uuid NOT NULL,
	"approval_id" uuid DEFAULT gen_random_uuid() NOT NULL,
	"approved_by_tenant" text NOT NULL,
	"dataset" text NOT NULL,
	"label" text NOT NULL,
	"approved_at" timestamp with time zone DEFAULT now() NOT NULL,
	"revoked_at" timestamp with time zone,
	CONSTRAINT "agency_sources_report_id_project_id_pk" PRIMARY KEY("report_id","project_id"),
	CONSTRAINT "agency_sources_approval_id_unique" UNIQUE("approval_id")
);
--> statement-breakpoint
ALTER TABLE "agency_reports" ADD CONSTRAINT "agency_reports_owner_project_id_projects_id_fk" FOREIGN KEY ("owner_project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agency_sources" ADD CONSTRAINT "agency_sources_report_id_agency_reports_id_fk" FOREIGN KEY ("report_id") REFERENCES "public"."agency_reports"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "agency_sources" ADD CONSTRAINT "agency_sources_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "agency_reports_owner_idx" ON "agency_reports" USING btree ("owner_project_id","created_at","id");--> statement-breakpoint
CREATE INDEX "agency_sources_project_idx" ON "agency_sources" USING btree ("project_id","approved_at");