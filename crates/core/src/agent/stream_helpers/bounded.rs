/// Límite máximo de herramientas pendientes rastreadas en `StreamParseState`.
pub const MAX_PENDING_TOOLS: usize = 128;
/// Límite máximo de índices de paso de Antigravity recordados en `StreamParseState`.
pub const MAX_SEEN_AGY_STEPS: usize = 4096;

/// Mapa acotado con expulsión FIFO para evitar crecimiento ilimitado en sesiones largas.
#[derive(Debug)]
pub struct BoundedMap<K, V, const MAX: usize> {
    map: std::collections::HashMap<K, V>,
    order: std::collections::VecDeque<K>,
}

impl<K, V, const MAX: usize> Default for BoundedMap<K, V, MAX> {
    fn default() -> Self {
        Self {
            map: std::collections::HashMap::new(),
            order: std::collections::VecDeque::new(),
        }
    }
}

impl<K, V, const MAX: usize> BoundedMap<K, V, MAX>
where
    K: Eq + std::hash::Hash + Clone,
{
    pub fn insert(&mut self, key: K, value: V) -> Option<V> {
        if self.map.contains_key(&key) {
            return self.map.insert(key, value);
        }
        while self.map.len() >= MAX {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.map.remove(&oldest);
        }
        if self.order.len() > MAX.saturating_mul(2) {
            self.order.retain(|k| self.map.contains_key(k));
        }
        self.order.push_back(key.clone());
        self.map.insert(key, value)
    }

    pub fn remove<Q>(&mut self, key: &Q) -> Option<V>
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.remove(key)
    }

    pub fn get<Q>(&self, key: &Q) -> Option<&V>
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.get(key)
    }

    pub fn contains_key<Q>(&self, key: &Q) -> bool
    where
        K: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.map.contains_key(key)
    }

    pub fn len(&self) -> usize {
        self.map.len()
    }

    pub fn is_empty(&self) -> bool {
        self.map.is_empty()
    }

    pub fn clear(&mut self) {
        self.map.clear();
        self.order.clear();
    }
}

/// Conjunto acotado con expulsión FIFO para evitar crecimiento ilimitado en sesiones largas.
#[derive(Debug)]
pub struct BoundedSet<T, const MAX: usize> {
    set: std::collections::HashSet<T>,
    order: std::collections::VecDeque<T>,
}

impl<T, const MAX: usize> Default for BoundedSet<T, MAX> {
    fn default() -> Self {
        Self {
            set: std::collections::HashSet::new(),
            order: std::collections::VecDeque::new(),
        }
    }
}

impl<T, const MAX: usize> BoundedSet<T, MAX>
where
    T: Eq + std::hash::Hash + Clone,
{
    pub fn insert(&mut self, value: T) -> bool {
        if self.set.contains(&value) {
            return false;
        }
        while self.set.len() >= MAX {
            let Some(oldest) = self.order.pop_front() else {
                break;
            };
            self.set.remove(&oldest);
        }
        self.order.push_back(value.clone());
        self.set.insert(value)
    }

    pub fn contains<Q>(&self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.set.contains(value)
    }

    pub fn remove<Q>(&mut self, value: &Q) -> bool
    where
        T: std::borrow::Borrow<Q>,
        Q: std::hash::Hash + Eq + ?Sized,
    {
        self.set.remove(value)
    }

    pub fn len(&self) -> usize {
        self.set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    pub fn clear(&mut self) {
        self.set.clear();
        self.order.clear();
    }
}
