//! Состояние колоды: очередь нерешённых карт, история решений и отмена.

use std::collections::{HashMap, VecDeque};
use std::sync::Arc;

use crate::model::{Action, MediaItem};

/// Колода одной папки. Все файлы лежат в `all`, нерешённые карты — в очереди
/// `queue` (её начало — верх колоды), решения — в `decided`, а `history` хранит
/// порядок принятия решений для отмены.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Session {
    all: Arc<[MediaItem]>,
    /// id → позиция в `all`, чтобы быстро находить карту по id.
    by_id: HashMap<i64, usize>,
    queue: VecDeque<i64>,
    decided: HashMap<i64, Action>,
    history: Vec<i64>,
}

impl Session {
    /// `history` — решения из черновика в порядке принятия. Решения по файлам,
    /// которых больше нет в папке, игнорируются.
    pub fn new(all: Vec<MediaItem>, history: Vec<(i64, Action)>) -> Session {
        let by_id: HashMap<i64, usize> = all.iter().enumerate().map(|(pos, item)| (item.id, pos)).collect();
        let mut decided = HashMap::with_capacity(history.len());
        let mut order = Vec::with_capacity(history.len());
        for (id, action) in history {
            if by_id.contains_key(&id) && decided.insert(id, action).is_none() {
                order.push(id);
            }
        }
        let queue: VecDeque<i64> = all.iter().map(|i| i.id).filter(|id| !decided.contains_key(id)).collect();
        Session { all: all.into(), by_id, queue, decided, history: order }
    }

    pub fn total(&self) -> usize {
        self.all.len()
    }

    /// Сколько карт ещё ждёт решения (отложенные «позже» тоже здесь).
    pub fn remaining(&self) -> usize {
        self.queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    pub fn count(&self, action: Action) -> usize {
        self.decided.values().filter(|a| **a == action).count()
    }

    /// Суммарный размер файлов с данным решением.
    pub fn size_of(&self, action: Action) -> u64 {
        self.all.iter().filter(|i| self.decided.get(&i.id) == Some(&action)).map(|i| i.size).sum()
    }

    pub fn is_decided(&self, id: i64) -> bool {
        self.decided.contains_key(&id)
    }

    /// Первые `n` карт очереди (верх колоды и следующие за ним).
    pub fn next(&self, n: usize) -> Vec<MediaItem> {
        self.queue.iter().take(n).filter_map(|id| self.item(*id)).collect()
    }

    /// Первые `n` карт очереди, подходящих под условие `keep` (например, карты
    /// одной пачки). Порядок очереди сохраняется.
    pub fn next_where(&self, n: usize, keep: impl Fn(i64) -> bool) -> Vec<MediaItem> {
        self.queue.iter().filter(|id| keep(**id)).take(n).filter_map(|id| self.item(*id)).collect()
    }

    pub fn top(&self) -> Option<MediaItem> {
        self.next(1).into_iter().next()
    }

    /// Карта по id (например, для анимации вылета).
    pub fn item(&self, id: i64) -> Option<MediaItem> {
        self.by_id.get(&id).and_then(|pos| self.all.get(*pos)).cloned()
    }

    /// Принять решение по верхней карте. Возвращает `false`, если карта уже
    /// решена или её нет в очереди.
    pub fn decide(&mut self, id: i64, action: Action) -> bool {
        if self.queue.front() != Some(&id) {
            return false;
        }
        self.queue.pop_front();
        self.decided.insert(id, action);
        self.history.push(id);
        true
    }

    /// «Позже»: верхняя карта уходит в конец текущей пачки `pack` и вернётся,
    /// когда остальные карты пачки будут разобраны. Решения не записывает.
    /// Нельзя переносить её в самый конец очереди: там уже стоят карты
    /// следующих пачек, и колода (она показывает только открытую пачку) застрянет
    /// на отложенной карте, которую нельзя выбрать — верхом очереди будет чужая.
    pub fn later(&mut self, id: i64, pack: &[i64]) -> bool {
        if self.queue.front() != Some(&id) {
            return false;
        }
        let end = self.queue.iter().take_while(|card| pack.contains(*card)).count();
        match end {
            // Карта вне переданной пачки — ведём себя как раньше, в конец очереди.
            0 => {
                if self.queue.len() > 1 {
                    self.queue.rotate_left(1);
                }
            }
            // Единственная оставшаяся карта пачки остаётся наверху.
            1 => {}
            _ => {
                self.queue.pop_front();
                self.queue.insert(end - 1, id);
            }
        }
        true
    }

    /// Отменить последнее решение и вернуть карту на верх колоды.
    pub fn undo(&mut self) -> Option<(MediaItem, Action)> {
        let id = self.history.pop()?;
        let action = self.decided.remove(&id)?;
        let item = self.item(id)?;
        self.queue.push_front(id);
        Some((item, action))
    }

    /// Отменить несколько последних решений.
    pub fn undo_many(&mut self, n: usize) -> usize {
        let mut undone = 0;
        while undone < n && self.undo().is_some() {
            undone += 1;
        }
        undone
    }

    pub fn history_len(&self) -> usize {
        self.history.len()
    }

    pub fn action_of(&self, id: i64) -> Option<Action> {
        self.decided.get(&id).copied()
    }

    /// Все карты с данным решением.
    pub fn items_with(&self, action: Action) -> Vec<MediaItem> {
        self.all.iter().filter(|i| self.decided.get(&i.id) == Some(&action)).cloned().collect()
    }

    /// Сбросить весь черновик: все карты возвращаются в колоду в исходном порядке.
    pub fn clear(&mut self) {
        self.decided.clear();
        self.history.clear();
        self.queue = self.all.iter().map(|i| i.id).collect();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: i64, size: u64) -> MediaItem {
        MediaItem {
            id,
            rel: format!("{id}.jpg"),
            name: format!("{id}.jpg"),
            date: id,
            mtime: id,
            size,
        }
    }

    fn session() -> Session {
        Session::new(vec![item(1, 10), item(2, 20), item(3, 30)], vec![])
    }

    fn ids(items: &[MediaItem]) -> Vec<i64> {
        items.iter().map(|i| i.id).collect()
    }

    #[test]
    fn deciding_consumes_the_queue_in_order() {
        let mut s = session();
        assert_eq!(s.remaining(), 3);
        assert_eq!(s.top().unwrap().id, 1);
        assert_eq!(ids(&s.next(2)), [1, 2]);

        assert!(s.decide(1, Action::Keep));
        assert_eq!(s.top().unwrap().id, 2);
        assert_eq!(s.remaining(), 2);
        assert!(!s.decide(1, Action::Delete), "нельзя решить карту дважды");
        assert!(!s.decide(99, Action::Keep), "чужой id игнорируется");
        assert!(!s.decide(3, Action::Keep), "решать можно только верхнюю карту");
    }

    #[test]
    fn undo_restores_the_card_on_top() {
        let mut s = session();
        s.decide(1, Action::Delete);
        s.decide(2, Action::Keep);
        assert_eq!(s.count(Action::Keep), 1);
        assert_eq!(s.count(Action::Delete), 1);

        let (item, action) = s.undo().unwrap();
        assert_eq!((item.id, action), (2, Action::Keep));
        assert_eq!(s.top().unwrap().id, 2, "карта возвращается на верх колоды");
        assert_eq!(s.count(Action::Keep), 0);
        assert!(s.undo().is_some());
        assert!(s.undo().is_none());
        assert_eq!(s.remaining(), 3);
        assert_eq!(ids(&s.next(3)), [1, 2, 3]);
    }

    #[test]
    fn draft_is_restored_from_history() {
        let mut s = Session::new(
            vec![item(1, 10), item(2, 20), item(3, 30)],
            vec![(1, Action::Delete), (3, Action::Delete)],
        );
        assert_eq!(s.top().unwrap().id, 2);
        assert_eq!(s.size_of(Action::Delete), 40);
        assert_eq!(ids(&s.items_with(Action::Delete)), [1, 3]);

        s.clear();
        assert_eq!(s.remaining(), 3);
        assert_eq!(s.history_len(), 0);
        assert_eq!(ids(&s.next(3)), [1, 2, 3]);
    }

    #[test]
    fn history_with_unknown_ids_is_ignored() {
        let s = Session::new(vec![item(1, 10), item(2, 20)], vec![(1, Action::Keep), (77, Action::Delete)]);
        assert_eq!(s.remaining(), 1);
        assert_eq!(s.count(Action::Delete), 0);
        assert_eq!(s.top().unwrap().id, 2);
    }

    #[test]
    fn later_moves_the_card_to_the_back() {
        let mut s = session();
        assert!(s.later(1, &[1, 2, 3]));
        assert_eq!(ids(&s.next(3)), [2, 3, 1], "отложенная карта возвращается после остальных");
        assert_eq!(s.remaining(), 3, "отложенная карта не решена");
        assert_eq!(s.history_len(), 0);
        assert!(!s.later(1, &[1, 2, 3]), "отложить можно только верхнюю карту");

        // Разбираем остальные — отложенная снова оказывается наверху.
        assert!(s.decide(2, Action::Keep));
        assert!(s.decide(3, Action::Delete));
        assert_eq!(s.top().unwrap().id, 1);
        assert!(s.decide(1, Action::Favorite));
        assert_eq!(s.remaining(), 0);
        assert_eq!(s.count(Action::Favorite), 1);
    }

    #[test]
    fn later_on_the_last_card_keeps_it_on_top() {
        let mut s = Session::new(vec![item(1, 10)], vec![]);
        assert!(s.later(1, &[1]));
        assert_eq!(s.top().unwrap().id, 1);
        assert_eq!(s.remaining(), 1);
    }

    #[test]
    fn later_stays_inside_the_current_pack() {
        let mut s = Session::new((1..=15).map(|id| item(id, id as u64)).collect(), vec![]);
        let pack: Vec<i64> = s.next(12).into_iter().map(|i| i.id).collect();
        assert_eq!(pack, (1..=12).collect::<Vec<_>>());

        assert!(s.later(1, &pack));
        // Отложенная карта в конце пачки, но до карт следующей пачки.
        let expected: Vec<i64> = (2..=12).chain([1]).chain(13..=15).collect();
        assert_eq!(ids(&s.next(15)), expected);

        // Разбираем остальную пачку: отложенная карта остаётся верхом,
        // а не запирает колоду за картой из следующей пачки (13).
        for id in 2..=12 {
            assert!(s.decide(id, Action::Keep));
        }
        assert_eq!(s.top().unwrap().id, 1);
        assert!(s.decide(1, Action::Favorite));
        assert_eq!(s.remaining(), 3);
        assert_eq!(s.top().unwrap().id, 13);
        assert_eq!(s.history_len(), 12);
    }

    #[test]
    fn later_on_the_last_card_of_a_pack_does_not_jump_over_next_pack() {
        let mut s = Session::new((1..=15).map(|id| item(id, id as u64)).collect(), vec![]);
        let pack: Vec<i64> = s.next(12).into_iter().map(|i| i.id).collect();
        for id in 1..=11 {
            assert!(s.decide(id, Action::Keep));
        }
        // В пачке осталась только карта 12; за ней в очереди уже идут 13..15.
        assert!(s.later(12, &pack));
        assert_eq!(s.top().unwrap().id, 12);
        assert_eq!(ids(&s.next(4)), [12, 13, 14, 15]);
    }

    #[test]
    fn undo_after_later_puts_the_card_back_on_top() {
        let mut s = session();
        s.later(1, &[1, 2, 3]); // 2, 3, 1
        s.decide(2, Action::Keep); // 3, 1
        assert_eq!(s.top().unwrap().id, 3);
        let (item, action) = s.undo().unwrap();
        assert_eq!((item.id, action), (2, Action::Keep));
        assert_eq!(ids(&s.next(3)), [2, 3, 1]);
    }

    #[test]
    fn favorites_are_counted_separately() {
        let mut s = session();
        s.decide(1, Action::Favorite);
        s.decide(2, Action::Keep);
        s.decide(3, Action::Delete);
        assert_eq!(s.count(Action::Keep), 1);
        assert_eq!(s.count(Action::Favorite), 1);
        assert_eq!(s.count(Action::Delete), 1);
        assert_eq!(ids(&s.items_with(Action::Favorite)), [1]);
        assert_eq!(s.size_of(Action::Favorite), 10);
        assert_eq!(s.action_of(1), Some(Action::Favorite));
    }

    #[test]
    fn next_where_picks_cards_by_id() {
        let mut s = Session::new(
            vec![item(1, 10), item(2, 20), item(3, 30), item(4, 40), item(5, 50)],
            vec![],
        );
        // Пачка {2, 4}: показываем только её карты в порядке очереди.
        let pack: std::collections::HashSet<i64> = [2, 4].into_iter().collect();
        let shown = s.next_where(3, |id| pack.contains(&id));
        assert_eq!(ids(&shown), [2, 4]);

        // Решили 1 (не из пачки) и 2 — в пачке осталась только 4.
        assert!(s.decide(1, Action::Keep));
        assert!(s.decide(2, Action::Keep));
        assert_eq!(ids(&s.next_where(3, |id| pack.contains(&id))), [4]);
        assert_eq!(s.top().unwrap().id, 3);
        assert!(!s.later(4, &[2, 4]), "отложить можно только верхнюю карту");

        // Отложили 3 — она ушла в конец очереди, а верхом стала карта пачки 4.
        assert!(s.later(3, &[2, 4]));
        assert_eq!(s.top().unwrap().id, 4);
        assert_eq!(ids(&s.next_where(3, |id| pack.contains(&id))), [4]);
        assert_eq!(ids(&s.next(5)), [4, 5, 3]);
    }
}
