import {
	createFileRoute,
	useLocation,
	useRouter,
} from "@tanstack/react-router";
import { EyeIcon, EyeOffIcon, KeyRoundIcon } from "lucide-react";
import { type FormEvent, useEffect, useState } from "react";
import { forgetPopulation } from "@/admin/population/forget";
import { errorCode } from "@/api/fetcher";
import { useLogin } from "@/api/generated/auth/auth";
import { useGetSignInPhotos } from "@/api/generated/public/public";
import { AuthShell } from "@/components/auth-shell";
import { photoSlides } from "@/components/login-carousel";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import {
	Dialog,
	DialogContent,
	DialogDescription,
	DialogHeader,
	DialogTitle,
	DialogTrigger,
} from "@/components/ui/dialog";
import { Input } from "@/components/ui/input";
import { Label } from "@/components/ui/label";
import { Separator } from "@/components/ui/separator";
import { setCsrfToken } from "@/lib/csrf";
import { messageFor } from "@/lib/errors";
import { passkeysSupported, signInWithPasskey } from "@/lib/passkey";
import { AppQueryProvider } from "@/lib/query-client-provider";
import { safeAdminRedirect } from "@/lib/safe-redirect";

export const Route = createFileRoute("/masuk")({
	validateSearch: (search: Record<string, unknown>): { ke?: string } =>
		typeof search.ke === "string" ? { ke: search.ke } : {},
	component: SignInPage,
});

function SignInPage() {
	return (
		<AppQueryProvider>
			<SignIn />
		</AppQueryProvider>
	);
}

function SignIn() {
	useEffect(() => {
		document.title = "Masuk Pengelola Situs";
		// However the last User's session ended.
		forgetPopulation();
	}, []);
	const { ke } = Route.useSearch();
	const router = useRouter();
	// Whoever just set a password through an Access Link.
	const passwordSet = useLocation({
		select: (location) =>
			(location.state as { passwordSet?: boolean }).passwordSet === true,
	});
	const [showPassword, setShowPassword] = useState(false);
	const [remember, setRemember] = useState(false);
	const [supported] = useState(passkeysSupported);
	const [incomplete, setIncomplete] = useState(false);
	const [passkeyPending, setPasskeyPending] = useState(false);
	const [passkeyError, setPasskeyError] = useState<string | null>(null);

	function signedIn(session: { csrf_token: string }) {
		setCsrfToken(session.csrf_token);
		router.history.push(safeAdminRedirect(ke));
	}

	const login = useLogin({ mutation: { onSuccess: signedIn } });
	// Photos of published Albums, when there are any; the built-in slides
	// otherwise, also while they load or when they cannot be had.
	const photos = useGetSignInPhotos();
	const slides = photoSlides(photos.data ?? []);

	async function onPasskey() {
		setPasskeyError(null);
		setPasskeyPending(true);
		try {
			const session = await signInWithPasskey(remember);
			if (session) signedIn(session);
		} catch (error) {
			setPasskeyError(messageFor(errorCode(error) ?? "passkey_failed"));
		} finally {
			setPasskeyPending(false);
		}
	}

	function onSubmit(event: FormEvent<HTMLFormElement>) {
		event.preventDefault();
		const form = new FormData(event.currentTarget);
		const username = String(form.get("username") ?? "").trim();
		const password = String(form.get("password") ?? "");
		const blank = username === "" || password === "";
		setIncomplete(blank);
		if (blank) return;
		login.mutate({
			data: {
				username,
				password,
				remember,
			},
		});
	}

	return (
		<AuthShell
			title="Masuk Pengelola Situs"
			subtitle="Kelola isi situs dan data desa."
			slides={slides.length > 0 ? slides : undefined}
		>
			{passwordSet ? (
				<p
					role="status"
					className="mb-6 rounded-lg bg-primary-tint px-4 py-3 text-sm/relaxed"
				>
					<strong className="font-semibold">Kata sandi tersimpan.</strong> Masuk
					dengan nama pengguna yang diberikan bersama tautan Anda.
				</p>
			) : null}
			<form onSubmit={onSubmit} className="flex flex-col gap-4" noValidate>
				<div className="flex flex-col gap-2">
					<Label htmlFor="username">Nama pengguna</Label>
					<Input
						id="username"
						name="username"
						autoComplete="username"
						placeholder="Masukkan nama pengguna"
						required
					/>
				</div>
				<div className="flex flex-col gap-2">
					<div className="flex items-center justify-between">
						<Label htmlFor="password">Kata sandi</Label>
						<ForgotPassword />
					</div>
					<div className="relative">
						<Input
							id="password"
							name="password"
							type={showPassword ? "text" : "password"}
							autoComplete="current-password"
							placeholder="Masukkan kata sandi"
							className="pr-10"
							required
						/>
						<Button
							type="button"
							variant="ghost"
							size="icon-sm"
							className="absolute top-0.5 right-0.5"
							aria-pressed={showPassword}
							aria-label={
								showPassword ? "Sembunyikan kata sandi" : "Tampilkan kata sandi"
							}
							onClick={() => setShowPassword((on) => !on)}
						>
							{showPassword ? <EyeOffIcon /> : <EyeIcon />}
						</Button>
					</div>
				</div>
				<Label className="gap-2 font-normal">
					<Checkbox
						checked={remember}
						onCheckedChange={(checked) => setRemember(checked === true)}
					/>
					Ingat saya di perangkat ini
				</Label>
				{incomplete || login.error ? (
					<p role="alert" className="text-sm/relaxed text-destructive">
						{incomplete
							? "Isi nama pengguna dan kata sandi."
							: messageFor(login.error?.messageCode ?? "internal_error")}
					</p>
				) : null}
				<Button type="submit" size="lg" disabled={login.isPending}>
					{login.isPending ? "Memproses…" : "Masuk"}
				</Button>
			</form>
			{supported ? (
				<div className="mt-4 flex flex-col gap-4">
					<div className="flex items-center gap-3 text-sm text-muted-foreground">
						<Separator className="flex-1" />
						atau masuk dengan
						<Separator className="flex-1" />
					</div>
					{passkeyError ? (
						<p role="alert" className="text-sm/relaxed text-destructive">
							{passkeyError}
						</p>
					) : null}
					<Button
						type="button"
						variant="outline"
						size="lg"
						disabled={passkeyPending || login.isPending}
						onClick={() => void onPasskey()}
					>
						<KeyRoundIcon data-icon="inline-start" />
						Sidik jari, wajah, atau PIN perangkat
					</Button>
				</div>
			) : null}
		</AuthShell>
	);
}

// ADR 0007: there is no email reset. An Administrator issues a new link.
function ForgotPassword() {
	return (
		<Dialog>
			<DialogTrigger
				render={
					<Button
						type="button"
						variant="link"
						size="xs"
						className="h-auto p-0"
					/>
				}
			>
				Lupa kata sandi?
			</DialogTrigger>
			<DialogContent>
				<DialogHeader>
					<DialogTitle>Lupa kata sandi?</DialogTitle>
					<DialogDescription>
						Hubungi Administrator desa untuk mendapatkan tautan akses baru.
					</DialogDescription>
				</DialogHeader>
			</DialogContent>
		</Dialog>
	);
}
