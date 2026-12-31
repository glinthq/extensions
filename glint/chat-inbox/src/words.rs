//! The title of the tab and the native controls always follow Glint.
//! These are the labels the extension itself supplies.
#[derive(Clone, Copy)]
pub struct Words(usize);

impl Words {
    pub fn new(language: &str, locale: &str) -> Self {
        let index = |name| match name {
            "en" => Some(0),
            "ru" => Some(1),
            "fr" => Some(2),
            "ko" => Some(3),
            "zh-TW" => Some(4),
            _ => None,
        };
        Self(
            index(language)
                .or_else(|| index(locale))
                .unwrap_or_default(),
        )
    }

    pub fn pick(self, labels: [&'static str; 5]) -> &'static str {
        labels[self.0]
    }
}

macro_rules! words {
    ($($name:ident: $values:expr),* $(,)?) => {
        impl Words {
            $(pub fn $name(self) -> &'static str { self.pick($values) })*
        }
    }
}

words! {
    inbox: ["Chat Inbox","Входящие чатов","Boîte des discussions","채팅 수신함","聊天收件匣"],
    needs: ["Needs you","Ждут вас","À traiter","확인 필요","等你處理"],
    working: ["In progress","В работе","En cours","진행 중","進行中"],
    waiting: ["Waiting","Ожидают","En attente","대기 중","等待中"],
    planned: ["Planned","В планах","Prévu","예정","已規劃"],
    snoozed: ["Snoozed","Отложено","Reporté","미룸","已延後"],
    unread: ["Unread","Новых","Non lus","읽지 않음","未讀"],
    oldest: ["Oldest","Дольше всех","Le plus ancien","가장 오래됨","最久"],
    chats: ["Chats","Чатов","Discussions","채팅","聊天"],
    empty: ["No active chats or tasks","Нет активных чатов и задач","Aucune discussion ou tâche active","활성 채팅이나 작업이 없습니다","沒有進行中的聊天或工作"],
    all_clear: ["All caught up","Сейчас никто не ждёт","Tout est à jour","모두 확인했습니다","已全部處理"],
    partial: ["Some sources are missing","Часть данных недоступна","Données incomplètes","일부 정보가 없습니다","部分資料無法讀取"],
    all: ["All","Все","Tout","전체","全部"],
    family: ["Related chats","Связанные чаты","Discussions liées","관련 채팅","相關聊天"],
    more: ["Show more","Показать ещё","Voir plus","더 보기","顯示更多"],
    less: ["Show less","Свернуть","Réduire","접기","收合"],
    next: ["Next","Далее","Suite","다음","下一頁"],
    back: ["Back","Назад","Retour","이전","上一頁"],
    tomorrow: ["Tomorrow","Завтра","Demain","내일","明天"],
    monday: ["Next Monday","В понедельник","Lundi prochain","다음 월요일","下週一"],
    week: ["In a week","Через неделю","Dans une semaine","일주일 후","一週後"],
    snooze: ["Snooze","Отложить","Reporter","미루기","延後"],
    restore: ["Bring back","Вернуть","Rétablir","다시 표시","恢復"],
    today: ["Today","Сегодня","Aujourd’hui","오늘","今天"],
    tonight: ["Tonight","Вечером","Ce soir","오늘 밤","今晚"],
    overdue: ["Overdue","Просрочено","En retard","기한 지남","已逾期"],
    minute: ["m"," мин"," min","분"," 分"],
    hour: ["h"," ч"," h","시간"," 小時"],
    day: ["d"," дн"," j","일"," 天"],
    failed: ["CI failed","Сбой CI","Échec CI","CI 실패","CI 失敗"],
    running: ["CI running","Идёт CI","CI en cours","CI 진행 중","CI 執行中"],
    passed: ["CI passed","CI прошёл","CI réussie","CI 통과","CI 通過"],
    draft: ["Draft","Черновик","Brouillon","초안","草稿"],
    open: ["Open","Открыт","Ouverte","열림","開啟"],
    closed: ["Closed","Закрыт","Fermée","닫힘","已關閉"],
    merged: ["Merged","Влит","Fusionnée","병합됨","已合併"],
    offline: ["Offline · Open chat","Нет связи · Откройте чат","Hors ligne · Ouvrir la discussion","오프라인 · 채팅 열기","離線 · 開啟聊天"],
    permission: ["Permission in chat","Разрешение в чате","Autorisation dans la discussion","채팅에서 승인","在聊天中授權"],
    form: ["Form in chat","Форма в чате","Formulaire dans la discussion","채팅에서 양식 작성","在聊天中填寫表單"],
    answer: ["Check the chat","Откройте чат","Voir la discussion","채팅 확인","查看聊天"],
    review: ["Review changes","Проверить изменения","Relire les modifications","변경 사항 검토","審閱變更"],
    merge: ["Check before merging","Проверить перед слиянием","Vérifier avant fusion","병합 전 확인","合併前確認"],
    plan: ["Review plan","Проверить план","Relire le plan","계획 검토","審閱計畫"],
    task: ["Task","Задача","Tâche","작업","工作"],
    main: ["Main chat","Основной чат","Discussion principale","기본 채팅","主要聊天"],
    terminal: ["Terminal","Терминал","Terminal","터미널","終端機"],
    remote: ["Remote","Удалённо","À distance","원격","遠端"],
    keys: ["Shortcuts","Клавиши","Raccourcis","단축키","快速鍵"],
    help: ["J/K move · Enter open · Esc close · 1–9 choose · R tomorrow · ? help",
           "J/K выбор · Enter открыть · Esc закрыть · 1–9 ответ · R на завтра · ? помощь",
           "J/K parcourir · Entrée ouvrir · Échap fermer · 1–9 choisir · R demain · ? aide",
           "J/K 이동 · Enter 열기 · Esc 닫기 · 1–9 선택 · R 내일 · ? 도움말",
           "J/K 移動 · Enter 開啟 · Esc 關閉 · 1–9 選取 · R 明天 · ? 說明"],
}
