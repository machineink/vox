// The start: what Vox is, the door (sign in, or go in), what you do there, and the launcher.

import { Container, Loader, Paper, SimpleGrid } from "@mantine/core";
import { useEffect } from "react";
import { useApi } from "../../api/hooks";
import type { Me, Worlds } from "../../api/types";
import { Footer } from "../../components/Footer";
import { LiveWorld } from "../../components/LiveWorld";
import { Problem } from "../../components/Problem";
import { pendingLink } from "../launcher/link";
import { pendingInvite } from "../invite/invite";
import { pendingAuthorize } from "../oauth/authorize";
import { Downloads } from "./Downloads";
import { Features } from "./Features";
import { Pitch } from "./Pitch";
import { SignIn } from "./SignIn";
import { SignedIn } from "./SignedIn";

export function HomePage() {
  const me = useApi<Me>("/api/me");
  const worlds = useApi<Worlds>("/api/worlds");
  // signed in: an app's sign-in that began on /oauth goes back to it (apps need no character);
  // otherwise no character yet means make one first (the create page comes back here); then a
  // sign-in that began on /launcher, or on an invite link, goes back to it
  useEffect(() => {
    if (!me.data?.name) return;
    const app = pendingAuthorize();
    if (app) {
      location.replace(app);
      return;
    }
    if (!me.data.character) {
      location.href = "/create";
      return;
    }
    const back = pendingLink() ?? pendingInvite();
    if (back) location.replace(back);
  }, [me.data]);

  return (
    <>
    <LiveWorld worlds={worlds.data} />
    <Container size="lg" component="main" py={{ base: "xl", sm: 80 }}>
      <SimpleGrid cols={{ base: 1, md: 2 }} spacing={{ base: "xl", md: 64 }} style={{ alignItems: "center" }}>
        <Pitch />
        <Paper shadow="sm" aria-live="polite">
          {me.loading && !me.data ? (
            <Loader mx="auto" display="block" />
          ) : me.error ? (
            <Problem error={me.error} />
          ) : me.data?.name ? (
            <SignedIn me={me.data} onSignOut={() => void me.reload()} onChanged={() => void me.reload()} />
          ) : (
            <SignIn offered={me.data?.sign_in_with ?? []} through={me.data?.sign_in_through} alphaGate={me.data?.alpha_gate} ageGate={me.data?.age_gate} onDone={() => void me.reload()} />
          )}
        </Paper>
      </SimpleGrid>
    </Container>
    <Features />
    {/* signed in, the same buttons sit beside the launch code */}
    {!me.loading && !me.data?.name && <Downloads />}
    <Footer />
    </>
  );
}
