//! Allocation-friendly 2D spatial hash grid for fast proximity queries.

use std::collections::HashMap;

type CellEntry<T> = (f32, f32, T);

/// Uniform 2D spatial hash grid keyed on `(x, z)` world coordinates.
///
/// Cell bucket `Vec`s are retained and cleared on [`clear`](Self::clear) so
/// per-frame rebuilds avoid repeated heap allocations.
#[derive(Debug, Clone)]
pub struct SpatialHashGrid<T> {
    cell_size: f32,
    inv_cell_size: f32,
    cells: HashMap<(i32, i32), Vec<CellEntry<T>>>,
    count: usize,
}

impl<T> SpatialHashGrid<T> {
    /// Creates a new grid with the given positive cell size in world units.
    ///
    /// # Panics
    /// Panics if `cell_size` is not strictly positive and finite.
    pub fn new(cell_size: f32) -> Self {
        assert!(
            cell_size.is_finite() && cell_size > 0.0,
            "cell_size must be finite and > 0.0, got {cell_size}"
        );
        Self {
            cell_size,
            inv_cell_size: 1.0 / cell_size,
            cells: HashMap::new(),
            count: 0,
        }
    }

    /// Returns the configured cell size.
    pub fn cell_size(&self) -> f32 {
        self.cell_size
    }

    /// Removes all inserted items while retaining bucket capacities for reuse.
    pub fn clear(&mut self) {
        for bucket in self.cells.values_mut() {
            bucket.clear();
        }
        self.count = 0;
    }

    /// Inserts `value` at world position `(x, z)`.
    pub fn insert(&mut self, x: f32, z: f32, value: T) {
        let key = self.cell_coords(x, z);
        self.cells.entry(key).or_default().push((x, z, value));
        self.count += 1;
    }

    /// Returns the number of items currently stored in the grid.
    pub fn len(&self) -> usize {
        self.count
    }

    /// Returns `true` if the grid contains no items.
    pub fn is_empty(&self) -> bool {
        self.count == 0
    }

    /// Appends clones of all items within `radius` of `(x, z)` into `out`.
    pub fn query_radius(&self, x: f32, z: f32, radius: f32, out: &mut Vec<T>)
    where
        T: Clone,
    {
        if radius < 0.0 || self.count == 0 {
            return;
        }
        let r2 = radius * radius;
        let (min_cx, max_cx, min_cz, max_cz) = self.cell_bounds(x, z, radius);

        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                if let Some(bucket) = self.cells.get(&(cx, cz)) {
                    for (px, pz, val) in bucket {
                        let dx = *px - x;
                        let dz = *pz - z;
                        if dx * dx + dz * dz <= r2 {
                            out.push(val.clone());
                        }
                    }
                }
            }
        }
    }

    /// Appends `(value, distance_squared)` pairs for all items within `radius` of `(x, z)`.
    pub fn query_radius_with_dist(&self, x: f32, z: f32, radius: f32, out: &mut Vec<(T, f32)>)
    where
        T: Clone,
    {
        if radius < 0.0 || self.count == 0 {
            return;
        }
        let r2 = radius * radius;
        let (min_cx, max_cx, min_cz, max_cz) = self.cell_bounds(x, z, radius);

        for cz in min_cz..=max_cz {
            for cx in min_cx..=max_cx {
                if let Some(bucket) = self.cells.get(&(cx, cz)) {
                    for (px, pz, val) in bucket {
                        let dx = *px - x;
                        let dz = *pz - z;
                        let d2 = dx * dx + dz * dz;
                        if d2 <= r2 {
                            out.push((val.clone(), d2));
                        }
                    }
                }
            }
        }
    }

    #[inline]
    fn cell_coords(&self, x: f32, z: f32) -> (i32, i32) {
        (
            (x * self.inv_cell_size).floor() as i32,
            (z * self.inv_cell_size).floor() as i32,
        )
    }

    #[inline]
    fn cell_bounds(&self, x: f32, z: f32, radius: f32) -> (i32, i32, i32, i32) {
        let min_cx = ((x - radius) * self.inv_cell_size).floor() as i32;
        let max_cx = ((x + radius) * self.inv_cell_size).floor() as i32;
        let min_cz = ((z - radius) * self.inv_cell_size).floor() as i32;
        let max_cz = ((z + radius) * self.inv_cell_size).floor() as i32;
        (min_cx, max_cx, min_cz, max_cz)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn handles_negative_coordinates_and_boundaries() {
        let mut grid = SpatialHashGrid::new(10.0);
        grid.insert(-0.5, -0.5, 1u32);
        grid.insert(0.5, 0.5, 2u32);
        grid.insert(-10.1, -10.1, 3u32);
        grid.insert(25.0, -3.0, 4u32);

        assert_eq!(grid.len(), 4);
        assert!(!grid.is_empty());

        let mut out = Vec::new();
        grid.query_radius(0.0, 0.0, 1.0, &mut out);
        out.sort_unstable();
        assert_eq!(out, vec![1, 2]);

        out.clear();
        grid.query_radius(-10.0, -10.0, 0.5, &mut out);
        assert_eq!(out, vec![3]);
    }

    #[test]
    fn query_with_dist_and_clear_reuse() {
        let mut grid = SpatialHashGrid::new(5.0);
        grid.insert(0.0, 0.0, "origin");
        grid.insert(3.0, 4.0, "five_away");
        grid.insert(6.0, 0.0, "six_away");

        let mut hits = Vec::new();
        grid.query_radius_with_dist(0.0, 0.0, 5.0, &mut hits);
        hits.sort_by(|a, b| a.1.total_cmp(&b.1));
        assert_eq!(hits.len(), 2);
        assert_eq!(hits[0].0, "origin");
        assert!((hits[0].1 - 0.0).abs() < 1e-5);
        assert_eq!(hits[1].0, "five_away");
        assert!((hits[1].1 - 25.0).abs() < 1e-5);

        grid.clear();
        assert!(grid.is_empty());
        hits.clear();
        grid.query_radius_with_dist(0.0, 0.0, 10.0, &mut hits);
        assert!(hits.is_empty());
    }
}
