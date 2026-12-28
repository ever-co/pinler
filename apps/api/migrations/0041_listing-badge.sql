ALTER TABLE "product_profiles" ADD COLUMN "listing_badge_id" text;--> statement-breakpoint
ALTER TABLE "product_profiles" ADD COLUMN "listing_badge_created_at" timestamp with time zone;--> statement-breakpoint
ALTER TABLE "product_profiles" ADD CONSTRAINT "product_profiles_listing_badge_id_unique" UNIQUE("listing_badge_id");