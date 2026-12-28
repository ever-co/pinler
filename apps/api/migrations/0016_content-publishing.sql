CREATE TABLE "content_deliveries" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"webhook_id" uuid NOT NULL,
	"article_id" uuid NOT NULL,
	"event" text NOT NULL,
	"revision" integer,
	"state" text DEFAULT 'queued' NOT NULL,
	"attempts" integer DEFAULT 0 NOT NULL,
	"available_at" timestamp with time zone DEFAULT now() NOT NULL,
	"lease" uuid,
	"response_status" integer,
	"error" text,
	"delivered_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
CREATE TABLE "content_webhooks" (
	"id" uuid PRIMARY KEY DEFAULT gen_random_uuid() NOT NULL,
	"project_id" uuid NOT NULL,
	"url" text NOT NULL,
	"secret" text NOT NULL,
	"enabled" boolean DEFAULT true NOT NULL,
	"removed_at" timestamp with time zone,
	"created_at" timestamp with time zone DEFAULT now() NOT NULL,
	"updated_at" timestamp with time zone DEFAULT now() NOT NULL
);
--> statement-breakpoint
ALTER TABLE "content_articles" ADD COLUMN "published_revision" integer;--> statement-breakpoint
ALTER TABLE "content_articles" ADD COLUMN "published_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "content_deliveries" ADD CONSTRAINT "content_deliveries_webhook_id_content_webhooks_id_fk" FOREIGN KEY ("webhook_id") REFERENCES "public"."content_webhooks"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_deliveries" ADD CONSTRAINT "content_deliveries_article_id_content_articles_id_fk" FOREIGN KEY ("article_id") REFERENCES "public"."content_articles"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
ALTER TABLE "content_webhooks" ADD CONSTRAINT "content_webhooks_project_id_projects_id_fk" FOREIGN KEY ("project_id") REFERENCES "public"."projects"("id") ON DELETE restrict ON UPDATE no action;--> statement-breakpoint
CREATE INDEX "content_deliveries_state_idx" ON "content_deliveries" USING btree ("state","available_at");--> statement-breakpoint
CREATE INDEX "content_deliveries_webhook_idx" ON "content_deliveries" USING btree ("webhook_id","created_at","id");--> statement-breakpoint
CREATE INDEX "content_webhooks_project_idx" ON "content_webhooks" USING btree ("project_id","created_at","id");--> statement-breakpoint
CREATE INDEX "content_articles_project_published_idx" ON "content_articles" USING btree ("project_id","published_at","id");