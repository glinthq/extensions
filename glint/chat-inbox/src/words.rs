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
    inbox: ["Chat Inbox","Входящие","Réception","채팅 수신함","聊天收件匣"],
    needs: ["Needs you","Ждут вас","À traiter","확인 필요","等你處理"],
    working: ["In progress","В работе","En cours","진행 중","進行中"],
    idle: ["Idle","Простаивают","En pause","멈춤","閒置"],
    planned: ["Planned","В планах","Prévu","예정","已規劃"],
    snoozed: ["Snoozed","Отложено","Reporté","미룸","已延後"],
    longest: ["Longest wait","Дольше всех ждёт","Attente la plus longue","가장 오래 기다림","等候最久"],
    in_chats: ["In chats","В чатах","Discussions","채팅","聊天"],
    in_tasks: ["In tasks","В задачах","Tâches","작업","工作"],
    empty: ["No active chats or tasks","Нет активных чатов и задач","Aucune discussion ou tâche active","활성 채팅이나 작업이 없습니다","沒有進行中的聊天或工作"],
    empty_known: ["Nothing active in the available sources","В доступных источниках ничего нет","Rien d’actif dans les sources disponibles","사용 가능한 소스에 활성 항목이 없습니다","可用的來源中沒有進行中的項目"],
    empty_here: ["Nothing active under this filter","По этому фильтру ничего нет","Rien d’actif avec ce filtre","이 필터에 활성 항목이 없습니다","此篩選條件下沒有進行中的項目"],
    all_clear: ["All caught up","Сейчас никто не ждёт","Tout est à jour","모두 확인했습니다","已全部處理"],
    clear_here: ["Nothing needs you here","Здесь никто не ждёт","Rien à traiter ici","여기에는 확인할 항목이 없습니다","這裡沒有需要你處理的項目"],
    partial: ["Some sources are unavailable","Часть источников недоступна","Certaines sources sont indisponibles","일부 소스를 사용할 수 없습니다","部分來源無法使用"],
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
    minute: ["m"," мин"," min","분"," 分"],
    hour: ["h"," ч"," h","시간"," 小時"],
    day: ["d"," д"," j","일"," 天"],
    failed: ["CI failed","Сбой CI","Échec CI","CI 실패","CI 失敗"],
    running: ["CI running","CI идёт","CI en cours","CI 진행 중","CI 執行中"],
    passed: ["CI passed","CI прошёл","CI réussie","CI 통과","CI 通過"],
    draft: ["PR draft","PR черновик","PR brouillon","PR 초안","PR 草稿"],
    open: ["PR open","PR открыт","PR ouverte","PR 열림","PR 開啟"],
    closed: ["PR closed","PR закрыт","PR fermée","PR 닫힘","PR 已關閉"],
    merged: ["PR merged","PR влит","PR fusionnée","PR 병합됨","PR 已合併"],
    offline: ["Offline · Open chat","Нет связи · Откройте чат","Hors ligne · Ouvrir la discussion","오프라인 · 채팅 열기","離線 · 開啟聊天"],
    queued: ["Queued","В очереди","En file d’attente","대기열에 있음","排隊中"],
    permission: ["Permission in chat","Разрешение в чате","Autorisation dans la discussion","채팅에서 승인","在聊天中授權"],
    form: ["Form in chat","Форма в чате","Formulaire dans la discussion","채팅에서 양식 작성","在聊天中填寫表單"],
    answer: ["Check the chat","Откройте чат","Voir la discussion","채팅 확인","查看聊天"],
    review: ["Review changes","Проверить изменения","Relire les modifications","변경 사항 검토","審閱變更"],
    merge: ["Check before merging","Проверить перед слиянием","Vérifier avant fusion","병합 전 확인","合併前確認"],
    plan: ["Review plan","Проверить план","Relire le plan","계획 검토","審閱計畫"],
    stuck: ["Can’t go on without you","Без вас не продолжится","Ne peut pas avancer sans vous","확인해야 계속할 수 있습니다","需要你處理才能繼續"],
    task: ["Task","Задача","Tâche","작업","工作"],
    main: ["Main chat","Главный чат","Discussion principale","기본 채팅","主要聊天"],
    terminal: ["Terminal","Терминал","Terminal","터미널","終端機"],
    remote: ["Remote","Удалённый","À distance","원격","遠端"],
}
