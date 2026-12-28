ALTER TABLE "product_profiles" ADD COLUMN "report_share_hash" text;--> statement-breakpoint
ALTER TABLE "product_profiles" ADD COLUMN "report_share_expires_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "product_profiles" ADD CONSTRAINT "product_profiles_report_share_hash_unique" UNIQUE("report_share_hash");