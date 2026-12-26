//! The materials of models. Rules: `docs/formats/models.md`, section 4.

use headwater_formats::{GamePath, printable};

use super::{Loader, Material, NO_MATERIAL, Outcome, Usage};
use crate::models::Model;

impl Loader<'_> {
    /// One for each mesh.
    pub(super) fn materials_of_model(&mut self, model: &Model, skin: usize) -> Vec<usize> {
        let meshes = model.shape.meshes.iter();
        meshes
            .map(|mesh| match model.material(skin, mesh) {
                Some(name) => self.material_of_model(model, name),
                None if model.is_substitute => NO_MATERIAL,
                None => {
                    let name = &model.name;
                    let message = format!("{name}: a part has no material in skin {skin}");
                    self.warn(&message.clone(), message);
                    NO_MATERIAL
                }
            })
            .collect()
    }

    /// The first folder that has the file wins. A HYPOTHESIS: no model of the game has two such
    /// folders, so nothing shows which one it would take.
    fn material_of_model(&mut self, model: &Model, name: &[u8]) -> usize {
        let usage = Usage {
            is_model: true,
            ..Usage::default()
        };
        let mut tried = Vec::new();
        for folder in &model.folders {
            match GamePath::new([b"materials/", &folder[..], b"/", name, b".vmt"].concat()) {
                Ok(path) if self.game.find(&path).is_some() => return self.material(&path, usage),
                Ok(path) => tried.push(path.to_string()),
                Err(reason) => tried.push(reason),
            }
        }
        let tried = tried.join(", ");
        let key = (tried.clone().into_bytes(), true);
        if let Some(&number) = self.material_numbers.get(&key) {
            return number;
        }
        let name = printable(name);
        self.warn(
            &tried,
            format!(
                "material {name} ← {}: not found, tried {tried:?}",
                model.name
            ),
        );
        let number = self.add(Material::checkerboard(name, Outcome::Substituted));
        self.material_numbers.insert(key, number);
        number
    }
}
