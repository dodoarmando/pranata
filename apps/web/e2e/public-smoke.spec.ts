import { test } from "@playwright/test";
import { PHONE, publicPageChecks } from "./helpers/public-page";
import { publicRoutes } from "./public-routes";

test.use({ viewport: PHONE });

for (const route of publicRoutes()) publicPageChecks(route);
