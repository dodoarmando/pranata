import { createFileRoute } from "@tanstack/react-router";
import { AlbumForm } from "@/admin/content/album-form";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { useGetAlbum } from "@/api/generated/albums/albums";

export const Route = createFileRoute("/admin/situs/galeri/$id")({
	head: () => ({ meta: [{ title: "Ubah album · Admin Pranata" }] }),
	component: EditAlbum,
});

function EditAlbum() {
	const { id } = Route.useParams();
	const album = useGetAlbum(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail query={album}>
			{(item) => <AlbumForm key={item.id} item={item} />}
		</ContentDetail>
	);
}
