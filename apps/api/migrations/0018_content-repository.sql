CREATE TABLE "content_repositories" (
	"project_id" uuid PRIMARY KEY NOT NULL,
	"repository" text NOT NULL,
	"branch" text,
	"folder" text DEFAULT '' NOT NULL,
	"extension" text DEFAULT 'md' NOT NULL,
	"enabled" boolean DEFAULT true NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_repository_files" (
	"project_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"repository" text NOT NULL,
	"path" text NOT NULL,
	"sha" text NOT NULL,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "content_repository_files_project_id_repository_path_sha_pk" PRIMARY KEY("project_id","repository","path","sha")
);
--> statement-breakpoint
CREATE TABLE "content_repository_syncs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"event" text NOT NULL,
	"revision" integer,
	"repository" text NOT NULL,
	"path" text NOT NULL,
	"previous_path" text,
	"branch" text,
	"pull_request_number" integer,
	"pull_request_url" text,
	"state" text DEFAULT 'queued' NOT NULL,
	"attempts" integer DEFAULT 0 NOT NULL,
	"available_at" timestamp with time zone DEFAULT now() NOT NULL,
	"lease" uuid,
	"error" text,
	"sent_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_repositories" ADD CONSTRAINT "content_repositories_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_repository_files" ADD CONSTRAINT "content_repository_files_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_repository_files" ADD CONSTRAINT "content_repository_files_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_repository_syncs" ADD CONSTRAINT "content_repository_syncs_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_repository_syncs" ADD CONSTRAINT "content_repository_syncs_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_repository_files_article_idx" ON "content_repository_files" USING btree ("article_id","repository");--> statement-breakpoint
CREATE INDEX "content_repository_syncs_state_idx" ON "content_repository_syncs" USING btree ("state","available_at");--> statement-breakpoint
CREATE INDEX "content_repository_syncs_project_idx" ON "content_repository_syncs" USING btree ("project_id","created_at","id");