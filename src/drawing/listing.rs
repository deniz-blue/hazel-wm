use std::{
    cell::{Cell, RefCell},
    fmt,
    rc::Rc,
};

use smithay::utils::{Logical, Point, Rectangle};

use super::{drawable::Drawable, prepared::PreparedByScale, presence::Presence, store::SharedDrawable, window_picture::PictureElementIds};

#[derive(Clone, Copy, Debug, Default)]
pub struct LaidOut {
    pub shown: bool,
    pub area: Rectangle<f64, Logical>,
    pub slot: Option<Rectangle<f64, Logical>>,
    pub text_width: Option<i32>,
}

struct ContainerClaim(Rc<Cell<bool>>);

impl Drop for ContainerClaim {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

pub struct ListedDrawable {
    pub drawable: SharedDrawable,
    pub prepared: RefCell<PreparedByScale>,
    pub picture_ids: PictureElementIds,
    pub drawn_area: Cell<Option<Rectangle<f64, Logical>>>,
    pub drawn_clip: Cell<Option<Rectangle<f64, Logical>>>,
    pub laid_out: Cell<LaidOut>,
    pub presence: RefCell<Presence>,
    _claim: Option<ContainerClaim>,
}

impl ListedDrawable {
    pub fn new(drawable: SharedDrawable, presence: Presence) -> Result<Rc<Self>, String> {
        let claim = match &*drawable.borrow() {
            Drawable::Container(container) => {
                if container.listed.replace(true) {
                    return Err("a container can be in one list at a time; remove it from the other first".to_owned());
                }
                Some(ContainerClaim(container.listed.clone()))
            }
            _ => None,
        };
        Ok(Rc::new(Self {
            drawable,
            prepared: RefCell::default(),
            picture_ids: PictureElementIds::default(),
            drawn_area: Cell::new(None),
            drawn_clip: Cell::new(None),
            laid_out: Cell::default(),
            presence: RefCell::new(presence),
            _claim: claim,
        }))
    }

    pub fn is_leaving(&self) -> bool {
        self.presence.borrow().leaving
    }

    pub fn hit_by(&self, point: Point<f64, Logical>) -> bool {
        self.drawn_area.get().is_some_and(|area| area.contains(point)) && self.drawn_clip.get().is_none_or(|clip| clip.contains(point))
    }

    pub fn forget_drawing(&self) {
        self.laid_out.set(LaidOut::default());
        self.drawn_area.set(None);
        self.drawn_clip.set(None);
        if let Drawable::Container(container) = &*self.drawable.borrow() {
            container.children.items().iter().for_each(|child| child.forget_drawing());
        }
    }
}

#[derive(Clone, Default)]
pub struct Listing {
    items: Vec<Rc<ListedDrawable>>,
}

impl fmt::Debug for Listing {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "Listing({} items)", self.items.len())
    }
}

fn entering(animate: bool) -> Presence {
    if animate { Presence::arriving() } else { Presence::complete() }
}

impl Listing {
    pub fn items(&self) -> &[Rc<ListedDrawable>] {
        &self.items
    }

    pub fn from_items(items: Vec<Rc<ListedDrawable>>) -> Self {
        Self { items }
    }

    pub fn into_items(self) -> Vec<Rc<ListedDrawable>> {
        self.items
    }

    pub fn drawables(&self) -> Vec<SharedDrawable> {
        self.items.iter().filter(|item| !item.is_leaving()).map(|item| item.drawable.clone()).collect()
    }

    pub fn contains(&self, drawable: &SharedDrawable) -> bool {
        self.items.iter().any(|item| Rc::ptr_eq(&item.drawable, drawable) && !item.is_leaving())
    }

    pub fn holds(&self, drawable: &SharedDrawable) -> bool {
        self.items.iter().any(|item| Rc::ptr_eq(&item.drawable, drawable))
    }

    pub fn add(&mut self, drawable: SharedDrawable, animate: bool) -> Result<(), String> {
        if self.contains(&drawable) {
            return Err("the drawable is already in this list".to_owned());
        }
        match self.items.iter().find(|item| Rc::ptr_eq(&item.drawable, &drawable)) {
            Some(leaving) => leaving.presence.borrow_mut().leaving = false,
            None => self.items.push(ListedDrawable::new(drawable, entering(animate))?),
        }
        Ok(())
    }

    pub fn remove(&mut self, drawable: &SharedDrawable, animate: bool) -> Vec<SharedDrawable> {
        if animate {
            for item in self.items.iter().filter(|item| Rc::ptr_eq(&item.drawable, drawable)) {
                item.presence.borrow_mut().leaving = true;
            }
            return vec![];
        }
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.items).into_iter().partition(|item| Rc::ptr_eq(&item.drawable, drawable));
        self.items = kept;
        gone.into_iter().map(|item| item.drawable.clone()).collect()
    }

    pub fn replace(&mut self, drawables: Vec<SharedDrawable>, animate: bool) -> Result<Vec<SharedDrawable>, String> {
        for (index, drawable) in drawables.iter().enumerate() {
            if drawables[..index].iter().any(|earlier| Rc::ptr_eq(earlier, drawable)) {
                return Err(format!("drawable {} is already in the list at an earlier place", index + 1));
            }
        }
        let old = std::mem::take(&mut self.items);
        let mut replaced = vec![];
        for drawable in drawables {
            let existing = old.iter().find(|item| Rc::ptr_eq(&item.drawable, &drawable));
            match existing {
                Some(item) => {
                    item.presence.borrow_mut().leaving = false;
                    replaced.push(item.clone());
                }
                None => match ListedDrawable::new(drawable, entering(animate)) {
                    Ok(item) => replaced.push(item),
                    Err(error) => {
                        self.items = old;
                        return Err(error);
                    }
                },
            }
        }
        let mut gone = vec![];
        for (index, item) in old.iter().enumerate() {
            if replaced.iter().any(|kept| Rc::ptr_eq(kept, item)) {
                continue;
            }
            if animate {
                item.presence.borrow_mut().leaving = true;
                let predecessor = old[..index].iter().rev().find_map(|earlier| replaced.iter().position(|kept| Rc::ptr_eq(kept, earlier)));
                replaced.insert(predecessor.map_or(0, |position| position + 1), item.clone());
            } else {
                gone.push(item.drawable.clone());
            }
        }
        self.items = replaced;
        Ok(gone)
    }

    pub fn prune_departed(&mut self, now_ms: f64) -> Vec<SharedDrawable> {
        let (gone, kept): (Vec<_>, Vec<_>) = std::mem::take(&mut self.items).into_iter().partition(|item| item.presence.borrow().is_gone(now_ms));
        self.items = kept;
        gone.into_iter().map(|item| item.drawable.clone()).collect()
    }

    pub fn front_first(&self, keep: impl Fn(&Drawable) -> bool) -> Vec<Rc<ListedDrawable>> {
        let mut found: Vec<(usize, &Rc<ListedDrawable>)> =
            self.items.iter().enumerate().filter(|(_, item)| item.laid_out.get().shown && keep(&item.drawable.borrow())).collect();
        found.sort_by_key(|(index, item)| std::cmp::Reverse((item.drawable.borrow().placement().z, *index)));
        found.into_iter().map(|(_, item)| item.clone()).collect()
    }
}

pub fn visit_tree(items: &[Rc<ListedDrawable>], visit: &mut impl FnMut(&Rc<ListedDrawable>)) {
    for item in items {
        visit(item);
        if let Drawable::Container(container) = &*item.drawable.borrow() {
            visit_tree(container.children.items(), visit);
        }
    }
}
