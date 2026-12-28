CREATE TABLE "content_cms_connections" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"kind" text NOT NULL,
	"site_url" text NOT NULL,
	"login" text,
	"credentials" text NOT NULL,
	"publish_as" text DEFAULT 'publish' NOT NULL,
	"enabled" boolean DEFAULT true NOT NULL,
	"removed_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_cms_posts" (
	"connection_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"remote_id" text,
	"remote_url" text,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL,
	CONSTRAINT "content_cms_posts_connection_id_article_id_pk" PRIMARY KEY("connection_id","article_id")
);
--> statement-breakpoint
CREATE TABLE "content_cms_syncs" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"connection_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"event" text NOT NULL,
	"revision" integer,
	"state" text DEFAULT 'queued' NOT NULL,
	"attempts" integer DEFAULT 0 NOT NULL,
	"available_at" timestamp with time zone DEFAULT now() NOT NULL,
	"lease" uuid,
	"error" text,
	"remote_id" text,
	"remote_url" text,
	"sent_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_cms_connections" ADD CONSTRAINT "content_cms_connections_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_cms_posts" ADD CONSTRAINT "content_cms_posts_connection_id_content_cms_connections_id_fk" FOREIGN KEY ("connection_id") REFERENCES "public"."content_cms_connections"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_cms_posts" ADD CONSTRAINT "content_cms_posts_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_cms_syncs" ADD CONSTRAINT "content_cms_syncs_connection_id_content_cms_connections_id_fk" FOREIGN KEY ("connection_id") REFERENCES "public"."content_cms_connections"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_cms_syncs" ADD CONSTRAINT "content_cms_syncs_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_cms_connections_project_idx" ON "content_cms_connections" USING btree ("project_id","created_at","id");--> statement-breakpoint
CREATE INDEX "content_cms_syncs_state_idx" ON "content_cms_syncs" USING btree ("state","available_at");--> statement-breakpoint
CREATE INDEX "content_cms_syncs_connection_idx" ON "content_cms_syncs" USING btree ("connection_id","created_at","id");