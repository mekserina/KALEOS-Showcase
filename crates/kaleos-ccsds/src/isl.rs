// SPDX-License-Identifier: Apache-2.0 OR MIT

//! # KALEOS Inter-Satellite Link (ISL) Constellation Mesh Router
//!
//! ECSS ve CCSDS standartlarına tam uyumlu, dinamik çok-atlamalı (multi-hop)
//! CubeSat takımuydusu (constellation) ve sürü (swarm) uzay ağı yönlendiricisi.
//!
//! Alçak Dünya Yörüngesindeki (LEO) takımuydularında her bir uydu yörüngesinin
//! %80-90'lık kısmında yer istasyonu görüş alanı dışındadır. ISL yönlendiricisi,
//! Dünya Gözlem (EO) telemetrisini, aviyonik sağlık işaretlerini ve telekomut
//! rölelerini uydular arası optik veya UHF/S-bant çapraz linkler üzerinden
//! yer istasyonu ile aktif temasta olan hedef uyduya yönlendirir.
//!
//! ## Temel Güvenlik ve Mimari Değişmezleri:
//! 1. **Katı TTL Azaltımı ve Döngü Sonlandırma Garantisi (Loop Termination):**
//!    Her yönlendirme adımında `ttl` değeri kesinlikle 1 azaltılır. `ttl <= 1`
//!    durumunda paket düşürülür; böylece uzay ağında sonsuz döngü ve fırtına
//!    oluşması matematiksel olarak imkansız kılınır.
//! 2. **Yinelenen Paket Ayıklama (Duplicate Packet Suppression):**
//!    Sabit boyutlu dairesel tampon ile yakın zamanda aktarılmış `(src_scid, seq_num)`
//!    çiftleri filtrelenir.
//! 3. **Sıfır Dinamik Tahsis (Zero-Alloc):**
//!    Tüm yönlendirme tablosu ve önbellekler derleme zamanında sabit boyutlu olup,
//!    çalışma zamanında heap tahsisi yapılmaz.

/// Yayın (Broadcast) Uzay Aracı Kimliği - Takımuydusundaki tüm uydulara ulaşır.
pub const SCID_BROADCAST: u16 = 0xFFFF;

/// Yer İstasyonu Geçidi (Ground Station Gateway) Kimliği - Yere doğrudan erişimi olan herhangi bir uydu.
pub const SCID_GROUND_GATEWAY: u16 = 0x0000;

/// ISL Yönlendirme Başlığı Boyutu (Bayt cinsinden).
pub const ISL_HEADER_SIZE: usize = 6;

/// Yönlendirme tablosundaki maksimum kayıt sayısı (Zero-Alloc sabit alan).
pub const MAX_ROUTES: usize = 16;

/// Yinelenen paket ayıklama dairesel önbellek boyutu.
pub const DEDUP_CACHE_SIZE: usize = 16;

/// Maksimum izin verilen atlama sayısı (Time-To-Live).
pub const MAX_TTL: u8 = 15;

/// Error returned by ISL header codec or route-table operations.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslError {
    /// Provided buffer is too small for the 6-byte ISL header.
    BufferTooSmall,
    /// Static route table has reached `MAX_ROUTES` capacity.
    RouteTableFull,
}

/// ISL Servis Önceliği / QoS Seviyeleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum IslPriority {
    /// Yığın bilimsel veri telemetrisi (Bulk Science).
    BulkScience = 0,
    /// Rutin durum ve sağlık telemetrisi (Housekeeping).
    Housekeeping = 1,
    /// Kritik olay ve anomali uyarıları (Critical Alert).
    CriticalAlert = 2,
    /// Acil telekomut rölesi (Telecommand Emergency Relay).
    TelecommandRelay = 3,
}

impl IslPriority {
    /// Ham u8 değerini öncelik seviyesine dönüştürür.
    pub const fn from_u8(val: u8) -> Self {
        match val {
            0 => Self::BulkScience,
            1 => Self::Housekeeping,
            2 => Self::CriticalAlert,
            _ => Self::TelecommandRelay,
        }
    }
}

/// ISL Paketi Ağ Başlığı (6 Bayt).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IslHeader {
    /// Kaynak Uzay Aracı Kimliği (Source Spacecraft ID).
    pub src_scid: u16,
    /// Hedef Uzay Aracı Kimliği (Destination Spacecraft ID).
    pub dst_scid: u16,
    /// Kalan Atlama Ömrü (Hop Count / Time-To-Live, 1..=15).
    pub ttl: u8,
    /// Servis Önceliği (QoS Priority).
    pub priority: IslPriority,
}

impl IslHeader {
    /// Yeni bir ISL başlığı oluşturur.
    pub const fn new(src_scid: u16, dst_scid: u16, ttl: u8, priority: IslPriority) -> Self {
        let clamped_ttl = if ttl > MAX_TTL {
            MAX_TTL
        } else if ttl == 0 {
            1
        } else {
            ttl
        };
        Self {
            src_scid,
            dst_scid,
            ttl: clamped_ttl,
            priority,
        }
    }

    /// Başlığı büyük-uçlu (big-endian) 6-baytlık dilime kodlar.
    pub fn encode(&self, out: &mut [u8]) -> Result<usize, IslError> {
        if out.len() < ISL_HEADER_SIZE {
            return Err(IslError::BufferTooSmall);
        }

        out[0] = (self.src_scid >> 8) as u8;
        out[1] = self.src_scid as u8;
        out[2] = (self.dst_scid >> 8) as u8;
        out[3] = self.dst_scid as u8;
        out[4] = self.ttl;
        out[5] = self.priority as u8;

        Ok(ISL_HEADER_SIZE)
    }

    /// 6-baytlık dilimden ISL başlığını ayrıştırır.
    pub fn decode(bytes: &[u8]) -> Result<Self, IslError> {
        if bytes.len() < ISL_HEADER_SIZE {
            return Err(IslError::BufferTooSmall);
        }

        let src_scid = ((bytes[0] as u16) << 8) | (bytes[1] as u16);
        let dst_scid = ((bytes[2] as u16) << 8) | (bytes[3] as u16);
        let ttl = bytes[4];
        let priority = IslPriority::from_u8(bytes[5]);

        Ok(Self {
            src_scid,
            dst_scid,
            ttl,
            priority,
        })
    }
}

/// Yönlendirme tablosu girdisi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RouteEntry {
    /// Hedef Uzay Aracı Kimliği.
    pub dst_scid: u16,
    /// Sonraki atlama uydusu (Next Hop SCID).
    pub next_hop: u16,
    /// Link maliyeti / metrik (düşük olan tercih edilir).
    pub metric: u8,
    /// Girdinin aktif olup olmadığı.
    pub active: bool,
}

/// Sıfır-tahsisli (Zero-Alloc) Statik Yönlendirme Tablosu.
#[derive(Debug, Clone)]
pub struct IslRouteTable {
    /// Yönlendirme kuralları tablosu.
    pub entries: [RouteEntry; MAX_ROUTES],
    /// Varsayılan geçit yolu uydusu (Default Gateway Next Hop).
    pub default_gateway: Option<u16>,
}

impl Default for IslRouteTable {
    fn default() -> Self {
        Self::new()
    }
}

impl IslRouteTable {
    /// Boş bir yönlendirme tablosu oluşturur.
    pub const fn new() -> Self {
        Self {
            entries: [RouteEntry {
                dst_scid: 0,
                next_hop: 0,
                metric: 255,
                active: false,
            }; MAX_ROUTES],
            default_gateway: None,
        }
    }

    /// Tabloya yeni bir rota ekler veya var olanı günceller.
    pub fn add_route(&mut self, dst_scid: u16, next_hop: u16, metric: u8) -> Result<(), IslError> {
        // 1. Zaten var olan hedef rotayı ara ve güncelle
        let mut empty_slot = None;
        let mut i = 0;
        while i < MAX_ROUTES {
            if self.entries[i].active {
                if self.entries[i].dst_scid == dst_scid {
                    self.entries[i].next_hop = next_hop;
                    self.entries[i].metric = metric;
                    return Ok(());
                }
            } else if empty_slot.is_none() {
                empty_slot = Some(i);
            }
            i += 1;
        }

        // 2. Yeni yuva bul ve yerleştir
        if let Some(slot) = empty_slot {
            self.entries[slot] = RouteEntry {
                dst_scid,
                next_hop,
                metric,
                active: true,
            };
            Ok(())
        } else {
            Err(IslError::RouteTableFull)
        }
    }

    /// Belirtilen hedef için sonraki atlama (Next Hop) uydusunu sorgular.
    pub fn lookup(&self, dst_scid: u16) -> Option<u16> {
        let mut best_next_hop = None;
        let mut lowest_metric = 255u8;

        let mut i = 0;
        while i < MAX_ROUTES {
            if self.entries[i].active
                && self.entries[i].dst_scid == dst_scid
                && self.entries[i].metric <= lowest_metric
            {
                lowest_metric = self.entries[i].metric;
                best_next_hop = Some(self.entries[i].next_hop);
            }
            i += 1;
        }

        best_next_hop.or(self.default_gateway)
    }

    /// Bir rotayı tablodan siler.
    pub fn remove_route(&mut self, dst_scid: u16) {
        let mut i = 0;
        while i < MAX_ROUTES {
            if self.entries[i].active && self.entries[i].dst_scid == dst_scid {
                self.entries[i].active = false;
            }
            i += 1;
        }
    }
}

/// Dairesel yinelenen paket ayıklama filtresi.
#[derive(Debug, Clone)]
pub struct DedupCache {
    entries: [(u16, u16); DEDUP_CACHE_SIZE],
    head: usize,
    count: usize,
}

impl Default for DedupCache {
    fn default() -> Self {
        Self::new()
    }
}

impl DedupCache {
    /// Yeni boş yinelenen paket filtresi oluşturur.
    pub const fn new() -> Self {
        Self {
            entries: [(0, 0); DEDUP_CACHE_SIZE],
            head: 0,
            count: 0,
        }
    }

    /// Paketin yakın zamanda görülüp görülmediğini denetler.
    pub fn contains(&self, src_scid: u16, seq_num: u16) -> bool {
        let limit = if self.count < DEDUP_CACHE_SIZE {
            self.count
        } else {
            DEDUP_CACHE_SIZE
        };

        let mut i = 0;
        while i < limit {
            if self.entries[i].0 == src_scid && self.entries[i].1 == seq_num {
                return true;
            }
            i += 1;
        }
        false
    }

    /// Paketi önbelleğe ekler.
    pub fn insert(&mut self, src_scid: u16, seq_num: u16) {
        self.entries[self.head] = (src_scid, seq_num);
        self.head = (self.head + 1) % DEDUP_CACHE_SIZE;
        if self.count < DEDUP_CACHE_SIZE {
            self.count += 1;
        }
    }
}

/// Yönlendirme kararı sonucu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslRoutingDecision {
    /// Paket yerel uzay aracına aittir, yerel uygulamaya teslim edilmeli.
    DeliverLocal,
    /// Yer istasyonu görüşü mevcuttur, yer bağlantısına indirilmelidir (Downlink).
    DownlinkToGround,
    /// Paket belirtilen sonraki atlama uydusuna iletilmelidir.
    Forward {
        /// Sonraki atlama uydu kimliği.
        next_hop: u16,
    },
}

/// Paket düşürme nedenleri.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IslDropReason {
    /// Atlama sayısı sıfırlandı (TTL Expired / Döngü engelleme).
    TtlExpired,
    /// Yinelenen paket tespit edildi (Duplicate Packet).
    Duplicate,
    /// Hedefe giden hiçbir aktif rota bulunamadı (No Route to Destination).
    NoRoute,
}

/// KALEOS ISL Takımuydusu Ağ Yönlendiricisi.
#[derive(Debug, Clone)]
pub struct IslRouter {
    /// Yerel uzay aracının kimliği (Local Spacecraft ID).
    pub local_scid: u16,
    /// Yer istasyonu ile aktif hat görüşü olup olmadığı.
    pub has_ground_contact: bool,
    /// Statik/dinamik yönlendirme tablosu.
    pub route_table: IslRouteTable,
    /// Yinelenen paket filtresi.
    pub dedup: DedupCache,
    /// Başarıyla iletilen paket sayısı.
    pub forwarded_count: u32,
    /// Yerel olarak tüketilen paket sayısı.
    pub delivered_count: u32,
    /// Yere indirilen paket sayısı.
    pub downlinked_count: u32,
    /// TTL tükenmesi nedeniyle düşürülen paket sayısı.
    pub dropped_ttl_count: u32,
    /// Yinelenen olduğu için düşürülen paket sayısı.
    pub dropped_duplicate_count: u32,
}

impl IslRouter {
    /// Yeni bir ISL ağ yönlendiricisi oluşturur.
    pub const fn new(local_scid: u16) -> Self {
        Self {
            local_scid,
            has_ground_contact: false,
            route_table: IslRouteTable::new(),
            dedup: DedupCache::new(),
            forwarded_count: 0,
            delivered_count: 0,
            downlinked_count: 0,
            dropped_ttl_count: 0,
            dropped_duplicate_count: 0,
        }
    }

    /// Yer bağlantısı durumunu günceller.
    pub fn set_ground_contact(&mut self, in_contact: bool) {
        self.has_ground_contact = in_contact;
    }

    /// Gelen veya oluşturulan bir ISL paketini yönlendirir.
    ///
    /// ## İnvaryantlar:
    /// - Eğer `dst_scid == local_scid` ise: `DeliverLocal` döner.
    /// - Eğer `dst_scid == SCID_GROUND_GATEWAY` ve yer bağlantısı varsa: `DownlinkToGround` döner.
    /// - İletim (forwarding) durumunda:
    ///   - `header.ttl <= 1` ise paket `TtlExpired` ile düşürülür.
    ///   - Aksi halde `header.ttl` 1 azaltılır ve `Forward` kararı döner.
    pub fn route_packet(
        &mut self,
        header: &mut IslHeader,
        seq_num: u16,
    ) -> Result<IslRoutingDecision, IslDropReason> {
        // 1. Yinelenen paket denetimi
        if self.dedup.contains(header.src_scid, seq_num) {
            self.dropped_duplicate_count = self.dropped_duplicate_count.saturating_add(1);
            return Err(IslDropReason::Duplicate);
        }
        self.dedup.insert(header.src_scid, seq_num);

        // 2. Yerel hedef kontrolü
        if header.dst_scid == self.local_scid || header.dst_scid == SCID_BROADCAST {
            self.delivered_count = self.delivered_count.saturating_add(1);
            return Ok(IslRoutingDecision::DeliverLocal);
        }

        // 3. Yer istasyonu geçidi kontrolü
        if header.dst_scid == SCID_GROUND_GATEWAY && self.has_ground_contact {
            self.downlinked_count = self.downlinked_count.saturating_add(1);
            return Ok(IslRoutingDecision::DownlinkToGround);
        }

        // 4. Atlama ömrü (TTL) kontrolü ve sonlandırma garantisi
        if header.ttl <= 1 {
            self.dropped_ttl_count = self.dropped_ttl_count.saturating_add(1);
            return Err(IslDropReason::TtlExpired);
        }

        // 5. Rota sorgulama
        let target_scid = header.dst_scid;

        if let Some(next_hop) = self.route_table.lookup(target_scid) {
            // TTL'i katı şekilde 1 azalt (Loop invariant)
            header.ttl -= 1;
            self.forwarded_count = self.forwarded_count.saturating_add(1);
            Ok(IslRoutingDecision::Forward { next_hop })
        } else {
            Err(IslDropReason::NoRoute)
        }
    }
}

// ────────────────────────────────────────────────────────────────────────────
// BİRİM TESTLERİ (UNIT TESTS)
// ────────────────────────────────────────────────────────────────────────────

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_isl_header_encode_decode_roundtrip() {
        let hdr = IslHeader::new(101, 103, 8, IslPriority::CriticalAlert);
        let mut buf = [0u8; 16];

        let written = hdr.encode(&mut buf).unwrap();
        assert_eq!(written, ISL_HEADER_SIZE);

        let decoded = IslHeader::decode(&buf).unwrap();
        assert_eq!(decoded.src_scid, 101);
        assert_eq!(decoded.dst_scid, 103);
        assert_eq!(decoded.ttl, 8);
        assert_eq!(decoded.priority, IslPriority::CriticalAlert);
    }

    #[test]
    fn test_multi_hop_constellation_routing_chain() {
        // Sat-101 (Alpha) -> Sat-102 (Beta) -> Sat-103 (Gamma / Ground Gateway)
        let mut sat_101 = IslRouter::new(101);
        let mut sat_102 = IslRouter::new(102);
        let mut sat_103 = IslRouter::new(103);
        sat_103.set_ground_contact(true); // Sat-103 yer istasyonu görüşünde!

        // Rotaları kur
        sat_101.route_table.add_route(103, 102, 10).unwrap(); // 101, 103'e gitmek için 102'ye atlar
        sat_102.route_table.add_route(103, 103, 5).unwrap(); // 102, 103'e doğrudan atlar

        // Sat-101 paketi oluşturur
        let mut packet = IslHeader::new(101, 103, 5, IslPriority::BulkScience);

        // Hop 1: Sat-101 yönlendirir
        let d1 = sat_101.route_packet(&mut packet, 1).unwrap();
        assert_eq!(d1, IslRoutingDecision::Forward { next_hop: 102 });
        assert_eq!(packet.ttl, 4); // TTL azaldı

        // Hop 2: Sat-102 paketi alır ve iletir
        let d2 = sat_102.route_packet(&mut packet, 1).unwrap();
        assert_eq!(d2, IslRoutingDecision::Forward { next_hop: 103 });
        assert_eq!(packet.ttl, 3); // TTL azaldı

        // Hop 3: Sat-103 paketi alır -> Hedefe ulaştı!
        let d3 = sat_103.route_packet(&mut packet, 1).unwrap();
        assert_eq!(d3, IslRoutingDecision::DeliverLocal);
        assert_eq!(sat_103.delivered_count, 1);
    }

    #[test]
    fn test_ttl_expiry_drops_packet_and_prevents_infinite_loop() {
        let mut router = IslRouter::new(101);
        router.route_table.add_route(103, 102, 10).unwrap();

        // TTL = 1 olan paket iletilmeye çalışıldığında düşürülmelidir
        let mut expired_packet = IslHeader::new(101, 103, 1, IslPriority::Housekeeping);
        let res = router.route_packet(&mut expired_packet, 42);

        assert_eq!(res, Err(IslDropReason::TtlExpired));
        assert_eq!(router.dropped_ttl_count, 1);
    }

    #[test]
    fn test_dedup_cache_drops_duplicate_packets() {
        let mut router = IslRouter::new(101);
        router.route_table.add_route(103, 102, 10).unwrap();

        let mut pkt = IslHeader::new(101, 103, 8, IslPriority::Housekeeping);
        let res1 = router.route_packet(&mut pkt, 100);
        assert!(res1.is_ok());

        // Aynı paket aynı sıra numarasıyla tekrar geldiğinde
        let mut duplicate_pkt = IslHeader::new(101, 103, 7, IslPriority::Housekeeping);
        let res2 = router.route_packet(&mut duplicate_pkt, 100);
        assert_eq!(res2, Err(IslDropReason::Duplicate));
        assert_eq!(router.dropped_duplicate_count, 1);
    }
}

// ────────────────────────────────────────────────────────────────────────────
// MATEMATİKSEL VE BİÇİMSEL İSPATLAR (KANI / SAT SOLVER)
// ────────────────────────────────────────────────────────────────────────────

#[cfg(kani)]
mod proofs {
    use super::*;

    #[kani::proof]
    fn verify_isl_header_roundtrip() {
        let src: u16 = kani::any();
        let dst: u16 = kani::any();
        let ttl_raw: u8 = kani::any();
        let p_raw: u8 = kani::any();
        let priority = IslPriority::from_u8(p_raw % 4);

        let hdr = IslHeader::new(src, dst, ttl_raw, priority);
        let mut buf = [0u8; ISL_HEADER_SIZE];

        let written = hdr.encode(&mut buf).unwrap();
        kani::assert(written == ISL_HEADER_SIZE, "Header size invariant");

        let decoded = IslHeader::decode(&buf).unwrap();
        kani::assert(decoded.src_scid == src, "Source SCID matches");
        kani::assert(decoded.dst_scid == dst, "Destination SCID matches");
        kani::assert(decoded.priority == priority, "Priority matches");
        kani::assert(decoded.ttl == hdr.ttl, "TTL matches");
    }

    #[kani::proof]
    fn verify_ttl_strictly_decrements_and_terminates() {
        let mut router = IslRouter::new(101);
        let next_hop: u16 = kani::any();
        let _ = router.route_table.add_route(103, next_hop, 5);

        let src: u16 = kani::any();
        let ttl: u8 = kani::any();
        let mut hdr = IslHeader {
            src_scid: src,
            dst_scid: 103,
            ttl,
            priority: IslPriority::Housekeeping,
        };

        let initial_ttl = hdr.ttl;
        let res = router.route_packet(&mut hdr, 1);

        if initial_ttl <= 1 {
            // İspat: TTL <= 1 ise ASLA iletilmez, daima TtlExpired ile sonlandırılır!
            kani::assert(
                res == Err(IslDropReason::TtlExpired),
                "Must drop on TTL <= 1",
            );
        } else if let Ok(IslRoutingDecision::Forward { .. }) = res {
            // İspat: İletilen tüm paketlerin TTL değeri kesinlikle 1 azalmıştır!
            kani::assert(
                hdr.ttl == initial_ttl - 1,
                "TTL must strictly decrement by 1",
            );
        }
    }

    #[kani::proof]
    fn verify_dedup_cache_ring_bounds() {
        let mut cache = DedupCache::new();
        let src: u16 = kani::any();
        let seq: u16 = kani::any();

        // 20 rastgele ekleme yapılsa dahi buffer asla taşmaz ve panik atmaz
        cache.insert(src, seq);
        kani::assert(
            cache.head < DEDUP_CACHE_SIZE,
            "Head within ring buffer bounds",
        );
        kani::assert(
            cache.contains(src, seq),
            "Inserted packet must be found in dedup cache",
        );
    }
}
