import type { ReactNode } from "react";
import type { MediaRef } from "@/api/generated/model";
import { ImageUpload } from "@/components/image-upload";
import { Button } from "@/components/ui/button";
import {
	Card,
	CardContent,
	CardDescription,
	CardHeader,
	CardTitle,
} from "@/components/ui/card";
import { pickVariant } from "@/lib/media";

// The cover photo of an editor: the current one, upload, removal. `children`
// are fields that belong with the photo (a caption).
export function CoverCard({
	cover,
	onChange,
	readOnly,
	error,
	children,
}: Readonly<{
	cover: MediaRef | null;
	onChange: (cover: MediaRef | null) => void;
	readOnly: boolean;
	error: string | undefined;
	children?: ReactNode;
}>) {
	const variant = cover ? pickVariant(cover.variants) : undefined;
	return (
		<Card>
			<CardHeader>
				<CardTitle>Foto sampul</CardTitle>
				<CardDescription>JPEG, PNG atau WebP, maksimal 10 MB.</CardDescription>
			</CardHeader>
			<CardContent className="flex flex-col gap-4">
				{variant ? (
					<img
						src={variant.url}
						alt="Foto sampul saat ini"
						className="max-h-48 w-full rounded-lg object-cover"
					/>
				) : null}
				{readOnly ? (
					variant ? null : (
						<p className="text-sm/relaxed text-muted-foreground">
							Belum ada foto sampul.
						</p>
					)
				) : (
					<>
						<ImageUpload
							multiple={false}
							label={cover ? "Ganti foto sampul" : "Unggah foto sampul"}
							onUploaded={(asset) =>
								onChange({ id: asset.id, variants: asset.variants })
							}
						/>
						{cover ? (
							<div>
								<Button
									type="button"
									variant="ghost"
									size="sm"
									className="-ml-2.5"
									onClick={() => onChange(null)}
								>
									Hapus foto sampul
								</Button>
							</div>
						) : null}
					</>
				)}
				{error ? (
					<p role="alert" className="text-sm/relaxed text-destructive">
						{error}
					</p>
				) : null}
				{children}
			</CardContent>
		</Card>
	);
}
