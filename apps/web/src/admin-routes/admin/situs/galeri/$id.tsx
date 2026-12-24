import { createFileRoute } from "@tanstack/react-router";
import { AlbumForm } from "@/admin/content/album-form";
import { ContentDetail, FRESH_DETAIL } from "@/admin/content/content-detail";
import { useDocumentTitle } from "@/admin/document-title";
import { useGetAlbum } from "@/api/generated/albums/albums";

export const Route = createFileRoute("/admin/situs/galeri/$id")({
	component: EditAlbum,
});

function EditAlbum() {
	useDocumentTitle("Ubah album");
	const { id } = Route.useParams();
	const album = useGetAlbum(id, FRESH_DETAIL);
	// Keyed by id so moving between items never carries one's edits to another.
	return (
		<ContentDetail title="Ubah album" query={album}>
			{(item) => <AlbumForm key={item.id} item={item} />}
		</ContentDetail>
	);
}
