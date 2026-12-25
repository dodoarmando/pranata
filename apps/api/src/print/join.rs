//! Put the PDFs of a print's parts together as one document (D-87).

use lopdf::{Dictionary, Document, Object, ObjectId, dictionary};

/// What a page may inherit from the page tree it is taken out of.
const INHERITED: [&[u8]; 2] = [b"Resources", b"MediaBox"];

/// One document with the pages of `parts`, in their order.
pub(super) fn join(parts: &[Vec<u8>]) -> anyhow::Result<Vec<u8>> {
    let mut joined = Document::with_version("1.7");
    let pages_id = joined.new_object_id();
    let mut kids = Vec::new();
    for part in parts {
        let mut document = Document::load_mem(part)?;
        // Each part numbers its objects from 1.
        document.renumber_objects_with(joined.max_id + 1);
        for id in document.get_pages().into_values() {
            let page = adopted(&document, id, pages_id)?;
            document.objects.insert(id, Object::Dictionary(page));
            kids.push(Object::Reference(id));
        }
        joined.max_id = document.max_id;
        joined.objects.extend(document.objects);
    }
    let count = i64::try_from(kids.len())?;
    joined.objects.insert(
        pages_id,
        dictionary! { "Type" => "Pages", "Kids" => kids, "Count" => count }.into(),
    );
    let catalog = joined.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    joined.trailer.set("Root", catalog);
    // The parts' own catalogs and page trees have nothing pointing at them now.
    joined.prune_objects();
    joined.renumber_objects();
    joined.compress();
    let mut bytes = Vec::new();
    joined.save_to(&mut bytes)?;
    Ok(bytes)
}

/// The page `id` under the page tree `parent`, holding itself what it took
/// from the one it leaves.
fn adopted(document: &Document, id: ObjectId, parent: ObjectId) -> anyhow::Result<Dictionary> {
    let mut page = document.get_dictionary(id)?.clone();
    for key in INHERITED {
        let mut node = document.get_dictionary(id)?;
        while !node.has(key) {
            let Ok(above) = node.get(b"Parent").and_then(Object::as_reference) else {
                break;
            };
            node = document.get_dictionary(above)?;
        }
        if let Ok(value) = node.get(key) {
            page.set(key, value.clone());
        }
    }
    page.set("Parent", parent);
    Ok(page)
}
